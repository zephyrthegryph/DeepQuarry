use rustydream_protocol::codec::WireError;
use rustydream_protocol::world::{
    LifecycleVisualScalarEncoding, LifecycleVisualStateBlock,
    PINNED_LIFECYCLE_VISUAL_SCALAR_ENCODING_516_1687, decode_lifecycle_visual_state_block,
    encode_lifecycle_visual_state_block,
};

fn sample() -> LifecycleVisualStateBlock {
    LifecycleVisualStateBlock {
        scalar_0c: 1,
        scalar_0e: 2,
        scalar_14: 3,
        scalar_10_bits: 1.25f32.to_bits(),
        fixed_words: [10, 11, 12, 13, 14, 15, 16, 17, 18],
        matrix_values: vec![20, 21, 22],
        gradient_stops: vec![[30, 31], [32, 33]],
        gradient_flags: Some([0x40, 0x41]),
        property_tail: vec![0x2b, 0, 0xff, 0xaa],
    }
}

#[test]
fn pinned_visual_state_roundtrips_losslessly() {
    let expected = sample();
    let bytes = encode_lifecycle_visual_state_block(
        &expected,
        PINNED_LIFECYCLE_VISUAL_SCALAR_ENCODING_516_1687,
    )
    .unwrap();
    assert_eq!(
        usize::from(u16::from_le_bytes([bytes[0], bytes[1]])),
        bytes.len() - 2 - expected.property_tail.len()
    );
    assert_eq!(
        decode_lifecycle_visual_state_block(
            &bytes,
            PINNED_LIFECYCLE_VISUAL_SCALAR_ENCODING_516_1687,
            u16::MAX as usize,
        )
        .unwrap(),
        expected
    );
    let fixed_end = 2 + usize::from(u16::from_le_bytes([bytes[0], bytes[1]]));
    for end in 0..fixed_end {
        assert!(
            decode_lifecycle_visual_state_block(
                &bytes[..end],
                PINNED_LIFECYCLE_VISUAL_SCALAR_ENCODING_516_1687,
                u16::MAX as usize,
            )
            .is_err(),
            "truncation at {end} was accepted"
        );
    }
}

#[test]
fn legacy_scalar_branch_is_distinct_and_checked() {
    let mut value = sample();
    value.scalar_10_bits = 0x1234;
    let bytes =
        encode_lifecycle_visual_state_block(&value, LifecycleVisualScalarEncoding::LegacyU16)
            .unwrap();
    assert_eq!(
        decode_lifecycle_visual_state_block(
            &bytes,
            LifecycleVisualScalarEncoding::LegacyU16,
            65535
        )
        .unwrap(),
        value
    );
    value.scalar_10_bits = 0x1_0000;
    assert!(matches!(
        encode_lifecycle_visual_state_block(&value, LifecycleVisualScalarEncoding::LegacyU16),
        Err(WireError::InvalidValue { .. })
    ));
}

#[test]
fn counts_and_outer_boundary_are_adversarially_bounded() {
    let bytes =
        encode_lifecycle_visual_state_block(&sample(), LifecycleVisualScalarEncoding::Float32)
            .unwrap();
    assert!(matches!(
        decode_lifecycle_visual_state_block(
            &bytes,
            LifecycleVisualScalarEncoding::Float32,
            usize::from(u16::from_le_bytes([bytes[0], bytes[1]])) - 1
        ),
        Err(WireError::LengthLimit { .. })
    ));

    let mut impossible_matrix = bytes.clone();
    // length prefix + 3 u16 + f32 + 9 u32
    impossible_matrix[48] = u8::MAX;
    assert!(matches!(
        decode_lifecycle_visual_state_block(
            &impossible_matrix,
            LifecycleVisualScalarEncoding::Float32,
            65535
        ),
        Err(WireError::UnexpectedEof { .. })
    ));

    let mut impossible_gradient = bytes.clone();
    let gradient_count_offset = 49 + 3 * 4;
    impossible_gradient[gradient_count_offset..gradient_count_offset + 2]
        .copy_from_slice(&u16::MAX.to_le_bytes());
    assert!(matches!(
        decode_lifecycle_visual_state_block(
            &impossible_gradient,
            LifecycleVisualScalarEncoding::Float32,
            65535
        ),
        Err(WireError::UnexpectedEof { .. })
    ));

    let mut extended_properties = bytes.clone();
    extended_properties.push(0);
    assert_eq!(
        decode_lifecycle_visual_state_block(
            &extended_properties,
            LifecycleVisualScalarEncoding::Float32,
            65535
        )
        .unwrap()
        .property_tail,
        [0x2b, 0, 0xff, 0xaa, 0]
    );
}

#[test]
fn gradient_flag_presence_is_canonical() {
    let mut value = sample();
    value.gradient_flags = None;
    assert!(matches!(
        encode_lifecycle_visual_state_block(&value, LifecycleVisualScalarEncoding::Float32),
        Err(WireError::InvalidValue { .. })
    ));
    value.gradient_stops.clear();
    value.gradient_flags = Some([0, 0]);
    assert!(matches!(
        encode_lifecycle_visual_state_block(&value, LifecycleVisualScalarEncoding::Float32),
        Err(WireError::InvalidValue { .. })
    ));
}
