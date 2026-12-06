use rustydream_protocol::codec::WireError;
use rustydream_protocol::world::{
    LIFECYCLE_SECTION_DESCRIPTORS_516_1687, LifecycleInterpolatedPosition,
    LifecycleInterpolatedPositionState, LifecycleInterpolationScalar, LifecyclePackedRectangle,
    LifecycleRectangleState, LifecycleReferenceLink, LifecycleReferenceLinkState,
    LifecycleReferenceWidth, decode_lifecycle_interpolated_position,
    decode_lifecycle_packed_rectangle, decode_lifecycle_reference_link,
    encode_lifecycle_interpolated_position, encode_lifecycle_packed_rectangle,
    encode_lifecycle_reference_link,
};

#[test]
fn section_eight_revision_branch_has_exact_boundaries() {
    let modern = LifecycleInterpolatedPosition {
        x: 0x1234,
        y: 0xabcd,
        scalar: LifecycleInterpolationScalar::ExplicitBits(1.5f32.to_bits()),
    };
    let bytes = encode_lifecycle_interpolated_position(modern, 0x0200).unwrap();
    assert_eq!(bytes, [0x34, 0x12, 0xcd, 0xab, 0, 0, 0xc0, 0x3f]);
    assert_eq!(
        decode_lifecycle_interpolated_position(&bytes, 0x0200).unwrap(),
        modern
    );
    for end in 0..bytes.len() {
        assert!(decode_lifecycle_interpolated_position(&bytes[..end], 0x0200).is_err());
    }
    assert!(decode_lifecycle_interpolated_position(&[0; 9], 0x0200).is_err());

    let legacy = LifecycleInterpolatedPosition {
        x: 7,
        y: 9,
        scalar: LifecycleInterpolationScalar::ReceiverDefault,
    };
    let bytes = encode_lifecycle_interpolated_position(legacy, 0x01ff).unwrap();
    assert_eq!(bytes, [7, 0, 9, 0]);
    assert_eq!(
        decode_lifecycle_interpolated_position(&bytes, 0x01ff).unwrap(),
        legacy
    );
    assert!(matches!(
        encode_lifecycle_interpolated_position(modern, 0x01ff),
        Err(WireError::InvalidValue { .. })
    ));
    assert!(matches!(
        encode_lifecycle_interpolated_position(legacy, 0x0200),
        Err(WireError::InvalidValue { .. })
    ));
    assert!(!LIFECYCLE_SECTION_DESCRIPTORS_516_1687[7].variable_tail);
}

#[test]
fn section_eight_state_matches_receiver_position_preservation() {
    let mut state = LifecycleInterpolatedPositionState {
        current: [32, 64],
        previous: [0, 0],
        scalar_bits: 0,
        render_offset: [2.0, -3.0],
    };
    state.apply(
        LifecycleInterpolatedPosition {
            x: 48,
            y: 32,
            scalar: LifecycleInterpolationScalar::ExplicitBits(2.0f32.to_bits()),
        },
        1.0f32.to_bits(),
        true,
    );
    assert_eq!(state.previous, [32, 64]);
    assert_eq!(state.current, [48, 32]);
    assert_eq!(state.render_offset, [-14.0, 29.0]);
    assert_eq!(state.scalar_bits, 2.0f32.to_bits());

    state.apply(
        LifecycleInterpolatedPosition {
            x: 1,
            y: 2,
            scalar: LifecycleInterpolationScalar::ReceiverDefault,
        },
        3.0f32.to_bits(),
        false,
    );
    assert_eq!(state.render_offset, [-14.0, 29.0]);
    assert_eq!(state.scalar_bits, 3.0f32.to_bits());
}

#[test]
fn section_six_and_seven_rectangle_is_signed_position_unsigned_extent() {
    let rectangle = LifecyclePackedRectangle {
        x: -32,
        y: 64,
        width: 96,
        height: 128,
    };
    let bytes = encode_lifecycle_packed_rectangle(rectangle);
    assert_eq!(
        decode_lifecycle_packed_rectangle(&bytes).unwrap(),
        rectangle
    );
    for end in 0..bytes.len() {
        assert!(decode_lifecycle_packed_rectangle(&bytes[..end]).is_err());
    }
    assert!(decode_lifecycle_packed_rectangle(&[0; 9]).is_err());
    assert_eq!(rectangle.is_icon_cell_aligned(32, 32), Some(true));
    assert_eq!(
        LifecyclePackedRectangle { x: 1, ..rectangle }.is_icon_cell_aligned(32, 32),
        Some(false)
    );
    assert_eq!(rectangle.is_icon_cell_aligned(0, 32), None);

    let mut state = LifecycleRectangleState::default();
    state.apply_section_6(rectangle);
    state.apply_section_7(rectangle, 32, 32).unwrap();
    assert_eq!(state.section_7_icon_cell_aligned, Some(true));
    let before = state;
    assert!(state.apply_section_7(rectangle, 0, 32).is_err());
    assert_eq!(state, before);
}

#[test]
fn section_three_reference_link_is_width_aware_and_owned() {
    let link = LifecycleReferenceLink { target: 0x1234 };
    for width in [
        LifecycleReferenceWidth::CompactU16,
        LifecycleReferenceWidth::ExtendedU32,
    ] {
        let bytes = encode_lifecycle_reference_link(link, width).unwrap();
        assert_eq!(
            decode_lifecycle_reference_link(&bytes, width).unwrap(),
            link
        );
        for end in 0..bytes.len() {
            assert!(decode_lifecycle_reference_link(&bytes[..end], width).is_err());
        }
    }
    assert!(
        encode_lifecycle_reference_link(
            LifecycleReferenceLink { target: 0x1_0000 },
            LifecycleReferenceWidth::CompactU16,
        )
        .is_err()
    );

    let mut state = LifecycleReferenceLinkState::default();
    state.apply(7, link, &[7, 0x1234]).unwrap();
    assert_eq!(state.target(7), Some(0x1234));
    let before = state.clone();
    assert!(
        state
            .apply(7, LifecycleReferenceLink { target: 9 }, &[7, 0x1234])
            .is_err()
    );
    assert_eq!(state, before);
}
