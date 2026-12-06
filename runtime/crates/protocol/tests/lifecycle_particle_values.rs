use rustydream_protocol::world::{
    LifecycleParticleProperty, LifecycleParticlePropertyState, LifecycleParticleValue,
    decode_lifecycle_particle_properties, decode_lifecycle_particle_value,
    encode_lifecycle_particle_properties, encode_lifecycle_particle_value,
};

fn roundtrip(value: LifecycleParticleValue) {
    let bytes = encode_lifecycle_particle_value(&value, 32).unwrap();
    assert_eq!(
        decode_lifecycle_particle_value(&bytes, 32, 1024).unwrap(),
        value
    );
    for end in 0..bytes.len() {
        assert!(
            decode_lifecycle_particle_value(&bytes[..end], 32, 1024).is_err(),
            "accepted truncation {end}"
        );
    }
}

#[test]
fn every_receiver_tag_family_roundtrips() {
    roundtrip(LifecycleParticleValue::Null);
    roundtrip(LifecycleParticleValue::ScalarPair {
        tag: 0,
        metadata: 1,
        id: 2,
        first: 3,
        second: Some(4),
    });
    roundtrip(LifecycleParticleValue::ScalarPair {
        tag: 0x82,
        metadata: 1,
        id: 2,
        first: 3,
        second: None,
    });
    roundtrip(LifecycleParticleValue::VectorPair {
        tag: 1,
        metadata: 2,
        first: [1, 2, 3],
        second: Some([4, 5, 6]),
    });
    roundtrip(LifecycleParticleValue::VectorPair {
        tag: 0xa1,
        metadata: 2,
        first: [1, 2, 3],
        second: None,
    });
    roundtrip(LifecycleParticleValue::MatrixPair {
        tag: 3,
        metadata: 3,
        first: (0..20).collect(),
        second: Some((20..40).collect()),
    });
    roundtrip(LifecycleParticleValue::FloatPairs {
        tag: 5,
        metadata: 4,
        values: vec![[1, 2], [3, 4]],
    });
    roundtrip(LifecycleParticleValue::TransformPairs {
        tag: 6,
        metadata: 5,
        values: vec![[6, 7]],
    });
    roundtrip(LifecycleParticleValue::Binary {
        tag: 4,
        metadata: 6,
        id: 7,
        left: Box::new(LifecycleParticleValue::Null),
        right: Box::new(LifecycleParticleValue::Unknown {
            tag: 9,
            metadata: 8,
            raw: vec![1, 2, 3],
        }),
    });
}

#[test]
fn recursive_depth_counts_and_declared_lengths_are_bounded() {
    let mut value = LifecycleParticleValue::Null;
    for _ in 0..4 {
        value = LifecycleParticleValue::Binary {
            tag: 4,
            metadata: 0,
            id: 0,
            left: Box::new(value),
            right: Box::new(LifecycleParticleValue::Null),
        };
    }
    let bytes = encode_lifecycle_particle_value(&value, 4).unwrap();
    assert!(decode_lifecycle_particle_value(&bytes, 3, 1024).is_err());
    assert!(encode_lifecycle_particle_value(&value, 3).is_err());

    let pairs = LifecycleParticleValue::FloatPairs {
        tag: 5,
        metadata: 0,
        values: vec![[0, 0]; 4],
    };
    let bytes = encode_lifecycle_particle_value(&pairs, 1).unwrap();
    assert!(decode_lifecycle_particle_value(&bytes, 1, 3).is_err());
    let mut oversized = bytes.clone();
    oversized[1..3].copy_from_slice(&u16::MAX.to_le_bytes());
    assert!(decode_lifecycle_particle_value(&oversized, 1, 10).is_err());
}

#[test]
fn section_ten_fixed_length_excludes_property_stream() {
    use rustydream_protocol::world::{
        LifecycleVisualScalarEncoding, LifecycleVisualStateBlock,
        decode_lifecycle_visual_state_block, encode_lifecycle_visual_state_block,
    };
    let value = LifecycleVisualStateBlock {
        scalar_0c: 0,
        scalar_0e: 0,
        scalar_14: 0,
        scalar_10_bits: 0,
        fixed_words: [0; 9],
        matrix_values: vec![],
        gradient_stops: vec![],
        gradient_flags: None,
        property_tail: vec![0, 0],
    };
    let bytes = encode_lifecycle_visual_state_block(&value, LifecycleVisualScalarEncoding::Float32)
        .unwrap();
    assert_eq!(usize::from(u16::from_le_bytes([bytes[0], bytes[1]])), 49);
    assert_eq!(bytes.len(), 53);
    assert_eq!(
        decode_lifecycle_visual_state_block(&bytes, LifecycleVisualScalarEncoding::Float32, 65535)
            .unwrap(),
        value
    );
}

#[test]
fn known_and_forward_unknown_property_records_roundtrip_and_apply() {
    let properties = vec![
        LifecycleParticleProperty::Known {
            code: 0x2b,
            value: LifecycleParticleValue::Null,
        },
        LifecycleParticleProperty::Known {
            code: 0x145,
            value: LifecycleParticleValue::ScalarPair {
                tag: 0,
                metadata: 1,
                id: 2,
                first: 3,
                second: Some(4),
            },
        },
        LifecycleParticleProperty::Unknown {
            code: 0x7777,
            marker: 1,
            raw: vec![5, 6, 7],
        },
        LifecycleParticleProperty::Unknown {
            code: 0x7778,
            marker: 0xff,
            raw: vec![],
        },
    ];
    let bytes = encode_lifecycle_particle_properties(&properties, 32).unwrap();
    assert_eq!(
        decode_lifecycle_particle_properties(&bytes, 32, 1024).unwrap(),
        properties
    );
    assert!(decode_lifecycle_particle_properties(&[0x2b, 0, 0, 8, 0], 32, 1024).is_err());
    let mut state = LifecycleParticlePropertyState::default();
    state.apply(&properties);
    assert!(matches!(
        state.value(0x2b),
        Some(LifecycleParticleValue::Null)
    ));
    assert!(state.value(0x7777).is_none());
}
