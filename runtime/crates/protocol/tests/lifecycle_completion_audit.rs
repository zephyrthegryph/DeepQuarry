use rustydream_protocol::world::{
    ATOM_LIFECYCLE_RECEIVER_TOPOLOGY_516_1687, LIFECYCLE_PARTICLE_PROPERTY_CODES_516_1687,
    LIFECYCLE_SECTION_COVERAGE_516_1687, LIFECYCLE_SECTION_DESCRIPTORS_516_1687,
    LifecycleHeader5161687, decode_lifecycle_header_516_1687, encode_lifecycle_header_516_1687,
};

#[test]
fn all_header_bits_have_exact_cursor_behavior() {
    for flags in 0u8..=u8::MAX {
        let header = LifecycleHeader5161687 {
            raw_flags: flags,
            optional_word_02: (flags & 2 != 0).then_some(0x2211),
            optional_word_04: (flags & 4 != 0).then_some(0x4433),
        };
        let mut bytes = encode_lifecycle_header_516_1687(&header).unwrap();
        bytes.extend_from_slice(&[0xaa, 0xbb]);
        let (decoded, tail) = decode_lifecycle_header_516_1687(&bytes).unwrap();
        assert_eq!(decoded, header);
        assert_eq!(tail, [0xaa, 0xbb]);
        assert_eq!(decoded.unknown_flags(), flags & !7);
    }
}

#[test]
fn pinned_receiver_branch_manifest_is_complete_and_consistent() {
    let topology = ATOM_LIFECYCLE_RECEIVER_TOPOLOGY_516_1687;
    assert_eq!(topology.header_known_mask, 0x07);
    assert_eq!(topology.context_word_version_gate, 0x01c0);
    assert_eq!(topology.creation_absolute_coordinates_gate, 0x01d0);
    assert_eq!(topology.creation_explicit_scalar_gate, 0x0200);
    assert_eq!(
        LIFECYCLE_SECTION_COVERAGE_516_1687.len(),
        topology.counted_sections as usize
    );
    assert!(
        LIFECYCLE_SECTION_COVERAGE_516_1687
            .iter()
            .all(|section| section.bounded_decoder
                && section.canonical_encoder
                && section.state_projection)
    );
    assert_eq!(
        LIFECYCLE_SECTION_DESCRIPTORS_516_1687[8].version_gate,
        Some(0x0200)
    );
    assert_eq!(
        LIFECYCLE_SECTION_DESCRIPTORS_516_1687[9].version_gate,
        Some(0x0202)
    );
    assert_eq!(LIFECYCLE_PARTICLE_PROPERTY_CODES_516_1687.len(), 16);
}

#[test]
fn contradictory_optional_header_words_are_rejected() {
    assert!(
        encode_lifecycle_header_516_1687(&LifecycleHeader5161687 {
            raw_flags: 0,
            optional_word_02: Some(1),
            optional_word_04: None
        })
        .is_err()
    );
    assert!(decode_lifecycle_header_516_1687(&[2, 1]).is_err());
}
