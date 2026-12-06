use rustydream_protocol::world::{
    LifecycleReferenceWidth, MapInternalValueCodecContext, MapPostSections5161687,
    MapSection9Entry5161687, decode_map_post_sections_516_1687,
    decode_map_section_9_entries_516_1687, decode_map_world_update_516_1687,
    encode_map_post_sections_516_1687, encode_map_section_9_entries_516_1687,
    encode_map_world_update_516_1687,
};

#[test]
fn section_9_big_endian_count_and_five_byte_entries_roundtrip() {
    let entries = vec![
        MapSection9Entry5161687 {
            tag: 1,
            value: 0x1122_3344,
        },
        MapSection9Entry5161687 {
            tag: 42,
            value: 1.5_f32.to_bits(),
        },
    ];
    let bytes = encode_map_section_9_entries_516_1687(&entries).unwrap();
    assert_eq!(&bytes[..2], &[0, 2]);
    assert_eq!(bytes.len(), 12);
    assert_eq!(
        decode_map_section_9_entries_516_1687(&bytes, 2).unwrap(),
        entries
    );
    for end in 0..bytes.len() {
        assert!(decode_map_section_9_entries_516_1687(&bytes[..end], 2).is_err());
    }
    assert!(decode_map_section_9_entries_516_1687(&bytes, 1).is_err());
    let mut trailing = bytes.clone();
    trailing.push(0);
    assert!(decode_map_section_9_entries_516_1687(&trailing, 2).is_err());
}

#[test]
fn retained_world_tails_decode_and_roundtrip() {
    let ctx = MapInternalValueCodecContext {
        reference_width: LifecycleReferenceWidth::ExtendedU32,
        maximum_depth: 16,
        maximum_list_count: 1024,
    };
    for hex in [
        "07030002000300020001304702000000000000000000000000004203000300000100000000010003000300000001000000000100ffff0000010000000001000801000000000100070000000100000000010000000000000000000000000000",
        "67000002000000020001304600000000000000000000000000004200000000000400000000010000000001000000000100000000000001000000000100ffff0000010000000001000201000000000100050000000100000000010000000000000000000000000000",
    ] {
        let bytes = hex
            .as_bytes()
            .chunks_exact(2)
            .map(|p| u8::from_str_radix(std::str::from_utf8(p).unwrap(), 16).unwrap())
            .collect::<Vec<_>>();
        let decoded = decode_map_world_update_516_1687(&bytes, ctx).unwrap();
        assert_eq!(
            encode_map_world_update_516_1687(&decoded, ctx).unwrap(),
            bytes
        );
    }
}

#[test]
fn terminal_state_is_at_most_one_semantic_byte_and_padding_is_lossless() {
    assert_eq!(
        decode_map_post_sections_516_1687(&[]),
        MapPostSections5161687 {
            trailing_state: None,
            ignored_padding: vec![]
        }
    );
    let raw = [7, 0, 0, 0, 0];
    let decoded = decode_map_post_sections_516_1687(&raw);
    assert_eq!(decoded.trailing_state, Some(7));
    assert_eq!(decoded.ignored_padding, vec![0; 4]);
    assert_eq!(encode_map_post_sections_516_1687(&decoded).unwrap(), raw);

    let padding_without_state = MapPostSections5161687 {
        trailing_state: None,
        ignored_padding: vec![1],
    };
    assert!(encode_map_post_sections_516_1687(&padding_without_state).is_err());
}
