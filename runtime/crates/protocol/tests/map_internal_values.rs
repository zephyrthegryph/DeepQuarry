use rustydream_protocol::world::{
    LifecycleReferenceWidth, MapInternalValue, MapInternalValueCodecContext, MapInternalValueState,
    MapUpdateCommonBlock5161687, MapUpdateExtendedFlags, MapUpdateExtendedPayload5161687,
    MapUpdateHeaderFlags, MapUpdatePrefix5161687, MapUpdatePrefixState5161687,
    decode_map_internal_value, decode_map_update_prefix_516_1687, encode_map_internal_value,
    encode_map_update_prefix_516_1687,
};

fn context(width: LifecycleReferenceWidth) -> MapInternalValueCodecContext {
    MapInternalValueCodecContext {
        reference_width: width,
        maximum_depth: 8,
        maximum_list_count: 16,
    }
}

fn roundtrip(value: MapInternalValue, width: LifecycleReferenceWidth) {
    let context = context(width);
    let bytes = encode_map_internal_value(&value, context).unwrap();
    assert_eq!(decode_map_internal_value(&bytes, context).unwrap(), value);
    for end in 0..bytes.len() {
        assert!(decode_map_internal_value(&bytes[..end], context).is_err());
    }
}

#[test]
fn every_specialized_516_1687_tag_roundtrips() {
    for width in [
        LifecycleReferenceWidth::CompactU16,
        LifecycleReferenceWidth::ExtendedU32,
    ] {
        roundtrip(
            MapInternalValue::Tag1 {
                word: 7,
                reference: 9,
            },
            width,
        );
        roundtrip(
            MapInternalValue::Tag2 {
                first: 1,
                metadata: 2,
                second: 3,
            },
            width,
        );
        roundtrip(
            MapInternalValue::Tag3 {
                first: 4,
                metadata: 5,
                second: 6,
            },
            width,
        );
        roundtrip(
            MapInternalValue::Tag4 {
                first: 7,
                second: 8,
            },
            width,
        );
        roundtrip(MapInternalValue::Text(b"binary-safe".to_vec()), width);
        roundtrip(MapInternalValue::Tag12Word(0x1234_5678), width);
        roundtrip(
            MapInternalValue::List(vec![
                MapInternalValue::Reserved(5),
                MapInternalValue::NumberBits(1.5_f32.to_bits()),
            ]),
            width,
        );
        roundtrip(MapInternalValue::NumberBits(42_f32.to_bits()), width);
    }
}

#[test]
fn all_default_switch_tags_are_exact_one_byte_values() {
    for tag in 0_u8..=u8::MAX {
        if matches!(tag, 1 | 2 | 3 | 4 | 6 | 12 | 15 | 42) {
            continue;
        }
        assert_eq!(
            decode_map_internal_value(&[tag], context(LifecycleReferenceWidth::ExtendedU32))
                .unwrap(),
            MapInternalValue::Reserved(tag)
        );
        assert!(
            decode_map_internal_value(&[tag, 0], context(LifecycleReferenceWidth::ExtendedU32))
                .is_err()
        );
    }
}

#[test]
fn list_count_depth_and_compact_reference_bounds_are_enforced() {
    let mut shallow = context(LifecycleReferenceWidth::ExtendedU32);
    shallow.maximum_depth = 0;
    let nested = MapInternalValue::List(vec![MapInternalValue::Reserved(0)]);
    assert!(encode_map_internal_value(&nested, shallow).is_err());
    assert!(decode_map_internal_value(&[15, 1, 0, 0], shallow).is_err());

    let mut count_limited = context(LifecycleReferenceWidth::ExtendedU32);
    count_limited.maximum_list_count = 1;
    assert!(decode_map_internal_value(&[15, 2, 0, 0, 0], count_limited).is_err());

    assert!(
        encode_map_internal_value(
            &MapInternalValue::Tag1 {
                word: 0,
                reference: 0x1_0000
            },
            context(LifecycleReferenceWidth::CompactU16),
        )
        .is_err()
    );
}

#[test]
fn global_projection_commits_owned_values() {
    let mut state = MapInternalValueState::default();
    assert_eq!(state.current(), None);
    state.commit(MapInternalValue::Text(b"eye-like value".to_vec()));
    assert_eq!(
        state.current(),
        Some(&MapInternalValue::Text(b"eye-like value".to_vec()))
    );
}

#[test]
fn retained_prefixes_stop_exactly_at_the_counted_tail() {
    for (hex, prefix_len) in [
        (
            "07030002000300020001304702000000000000000000000000004203000300000100000000010003000300000001000000000100ffff0000010000000001000801000000000100070000000100000000010000000000000000000000000000",
            31,
        ),
        (
            "67000002000000020001304600000000000000000000000000004200000000000400000000010000000001000000000100000000000001000000000100ffff0000010000000001000201000000000100050000000100000000010000000000000000000000000000",
            41,
        ),
    ] {
        let bytes = hex
            .as_bytes()
            .chunks_exact(2)
            .map(|p| u8::from_str_radix(std::str::from_utf8(p).unwrap(), 16).unwrap())
            .collect::<Vec<_>>();
        let (prefix, tail) = decode_map_update_prefix_516_1687(
            &bytes,
            context(LifecycleReferenceWidth::ExtendedU32),
        )
        .unwrap();
        assert_eq!(tail, &bytes[prefix_len..]);
        assert_eq!(
            encode_map_update_prefix_516_1687(
                &prefix,
                context(LifecycleReferenceWidth::ExtendedU32)
            )
            .unwrap(),
            bytes[..prefix_len]
        );
    }
}

#[test]
fn all_mask_prefix_roundtrips_and_commits_transactionally() {
    let prefix = MapUpdatePrefix5161687 {
        flags: MapUpdateHeaderFlags::new(0xff),
        primary_pair: Some([1, 2]),
        secondary_pair: Some([3, 4]),
        common: Some(MapUpdateCommonBlock5161687 {
            eye_is_mob: 0,
            eye: Some((1, 0x0200_0003)),
            state_byte: 2,
            words: [3, 4],
            scalars: [5, 6],
            position: [7, 8],
        }),
        skipped_a: Some([11, 12]),
        skipped_b: Some([13, 14]),
        client_state_byte: Some(15),
        global_value: Some(MapInternalValue::List(vec![MapInternalValue::NumberBits(
            16,
        )])),
        extended: Some(MapUpdateExtendedPayload5161687 {
            flags: MapUpdateExtendedFlags::new(0xff),
            client_byte_221: Some(17),
            client_byte_222: Some(18),
            client_word_21c: Some(19),
            primary_view_quad: Some([20, 21, 22, 23]),
            view_origin_pair: Some([24, 25]),
            view_delta_quad: Some([26, 27, 28, 29]),
            pixel_bounds_quad: Some([30, 31, 32, 33]),
        }),
    };
    let ctx = context(LifecycleReferenceWidth::ExtendedU32);
    let bytes = encode_map_update_prefix_516_1687(&prefix, ctx).unwrap();
    let (decoded, tail) = decode_map_update_prefix_516_1687(&bytes, ctx).unwrap();
    assert!(tail.is_empty());
    assert_eq!(decoded, prefix);
    for end in 0..bytes.len() {
        assert!(decode_map_update_prefix_516_1687(&bytes[..end], ctx).is_err());
    }
    let mut state = MapUpdatePrefixState5161687::default();
    assert_eq!(state.global_value().current(), None);
    state.commit_validated(&decoded);
    assert_eq!(
        state.global_value().current(),
        decoded.global_value.as_ref()
    );
}
