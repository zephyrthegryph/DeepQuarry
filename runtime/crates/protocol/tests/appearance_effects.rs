use rustydream_protocol::world::{
    APPEARANCE_FILTER_PARAMETER_LAYOUT_516_1687, APPEARANCE_FILTER_PARAMETER_MASK_516_1687,
    AppearanceCore, AppearanceExtendedFlags, AppearanceFilterNumericValidation,
    AppearanceFilterParameterSemantic, AppearanceFilterType, AppearanceOptionalMask,
    AppearanceOptionalSemantic, decode_appearance_description, decode_appearance_optional_fields,
    decode_appearance_optional_mask, decode_icon_filter_header, decode_icon_filter_sequence,
    decode_icon_transform, decode_single_blur_filter, decode_single_outline_filter,
    encode_appearance_optional_fields, encode_icon_filter_block, encode_pixel_position,
    encode_render_strings, validate_known_filter_numeric_safety,
};

#[test]
fn filter_parameter_mask_has_receiver_proven_dm_semantics() {
    assert_eq!(
        APPEARANCE_FILTER_PARAMETER_LAYOUT_516_1687
            .iter()
            .map(|entry| (entry.bit, entry.semantic))
            .collect::<Vec<_>>(),
        vec![
            (0x0001, AppearanceFilterParameterSemantic::Size),
            (0x0002, AppearanceFilterParameterSemantic::Color),
            (0x0004, AppearanceFilterParameterSemantic::X),
            (0x0008, AppearanceFilterParameterSemantic::Y),
            (0x0010, AppearanceFilterParameterSemantic::Offset),
            (0x0020, AppearanceFilterParameterSemantic::Flags),
            (0x0040, AppearanceFilterParameterSemantic::Repeat),
            (0x0100, AppearanceFilterParameterSemantic::Icon),
            (0x0200, AppearanceFilterParameterSemantic::RenderSource),
            (0x0400, AppearanceFilterParameterSemantic::ColorMatrix),
            (0x0800, AppearanceFilterParameterSemantic::Falloff),
            (0x1000, AppearanceFilterParameterSemantic::Radius),
            (0x2000, AppearanceFilterParameterSemantic::Space),
            (0x4000, AppearanceFilterParameterSemantic::Transform),
        ]
    );

    let bytes = hex("0101ab78563412010000803f");
    let sequence = decode_icon_filter_sequence(&bytes).unwrap();
    assert_eq!(sequence.records[0].alpha(), Some(0xab));
    assert_eq!(sequence.records[0].identity(), Some(0x1234_5678));
}

#[test]
fn packed_core_flags_expose_proven_dm_properties() {
    let core = AppearanceCore {
        discriminator: 0,
        icon_width: 32,
        icon_height: 32,
        direction: 2,
        raw_flags: 0x0080 | 0x0001 | 0x0002 | (3 << 3) | (3 << 12),
        layer: 2.0,
        optional_data: &[],
    };
    assert!(core.is_opaque());
    assert!(core.is_dense());
    assert_eq!(core.luminosity(), 3);
    assert_eq!(core.mouse_opacity(), 0);
    assert!(core.has_female_gender_flag());

    let default_mouse = AppearanceCore {
        raw_flags: 0,
        ..core
    };
    assert_eq!(default_mouse.mouse_opacity(), 1);
}

#[test]
fn filter_sequence_rejects_untraced_parameter_mask_bits() {
    // count=1, type=1, five-byte common prefix, then an extended mask with
    // parameter bit 0x8000. The pinned receiver analysis provides no length
    // for that bit, so accepting it would lose the next record boundary.
    let unknown_mask = [1, 1, 0, 0, 0, 0, 0, 0x80, 0x80, 0, 0];
    assert!(decode_icon_filter_sequence(&unknown_mask).is_err());
}

#[test]
fn generic_parameter_layout_is_complete_and_numeric_safety_is_opt_in() {
    let traced_mask = APPEARANCE_FILTER_PARAMETER_LAYOUT_516_1687
        .iter()
        .fold(0, |mask, descriptor| mask | descriptor.bit);
    assert_eq!(traced_mask, APPEARANCE_FILTER_PARAMETER_MASK_516_1687);

    let valid = hex("01010100000000010000803f");
    let sequence = decode_icon_filter_sequence(&valid).unwrap();
    assert_eq!(
        validate_known_filter_numeric_safety(&sequence.records[0]).unwrap(),
        AppearanceFilterNumericValidation::ValidatedKnownTypeAndMask
    );

    let mut nonfinite = valid.clone();
    nonfinite[8..12].copy_from_slice(&f32::NAN.to_le_bytes());
    let decoded = decode_icon_filter_sequence(&nonfinite).unwrap();
    assert!(validate_known_filter_numeric_safety(&decoded.records[0]).is_err());
    assert_eq!(
        decoded.encoded, nonfinite,
        "lossless decoding remains available"
    );

    let unknown = hex("01630100000000010000803f");
    let decoded = decode_icon_filter_sequence(&unknown).unwrap();
    assert_eq!(
        validate_known_filter_numeric_safety(&decoded.records[0]).unwrap(),
        AppearanceFilterNumericValidation::UnresolvedTypeOrMask
    );
}

#[test]
fn luminosity_and_blend_mode_optional_slots_are_typed() {
    let mask = AppearanceOptionalMask::from_raw(0x0182);
    let mut core = vec![0; 34];
    core.extend_from_slice(&mask.raw().to_le_bytes());
    core.extend_from_slice(&[3, 4]);
    let semantic = decode_appearance_optional_fields(&core)
        .unwrap()
        .into_iter()
        .map(|field| field.semantic().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        semantic,
        [
            AppearanceOptionalSemantic::Luminosity(3),
            AppearanceOptionalSemantic::BlendMode(4)
        ]
    );
}

#[test]
fn uncommon_static_optional_slots_preserve_signed_and_extended_values() {
    let mask = AppearanceOptionalMask::from_raw(0xc081);
    let mut core = vec![0; 34];
    core.extend_from_slice(&mask.raw().to_le_bytes());
    core.push((-3i8) as u8);
    core.extend_from_slice(&0x8123_4567u32.to_le_bytes());
    core.extend_from_slice(&(-96i16).to_le_bytes());
    core.extend_from_slice(&48i16.to_le_bytes());

    let fields = decode_appearance_optional_fields(&core).unwrap();
    assert_eq!(
        fields
            .iter()
            .map(|field| field.semantic().unwrap())
            .collect::<Vec<_>>(),
        [
            AppearanceOptionalSemantic::InfraLuminosity(-3),
            AppearanceOptionalSemantic::ExtendedAppearanceFlags(AppearanceExtendedFlags::from_raw(
                0x8123_4567
            )),
            AppearanceOptionalSemantic::MaptextSize {
                width: -96,
                height: 48,
            },
        ]
    );
    assert!(match fields[1].semantic().unwrap() {
        AppearanceOptionalSemantic::ExtendedAppearanceFlags(flags) => flags.tile_mover(),
        _ => false,
    });
    assert_eq!(
        encode_appearance_optional_fields(mask, &fields).unwrap(),
        &core[34..]
    );
}

#[test]
fn movement_size_optional_slots_are_typed() {
    let mask = AppearanceOptionalMask::from_raw(0x2090);
    let mut core = vec![0; 34];
    core.extend_from_slice(&mask.raw().to_le_bytes());
    core.extend_from_slice(&2.5f32.to_le_bytes());
    core.extend_from_slice(&12u16.to_le_bytes());
    let semantic = decode_appearance_optional_fields(&core)
        .unwrap()
        .into_iter()
        .map(|field| field.semantic().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        semantic,
        [
            AppearanceOptionalSemantic::GlideSize(2.5),
            AppearanceOptionalSemantic::PixelStepSize(12),
        ]
    );
}

fn hex(input: &str) -> Vec<u8> {
    input
        .as_bytes()
        .chunks_exact(2)
        .map(|pair| {
            let text = std::str::from_utf8(pair).unwrap();
            u8::from_str_radix(text, 16).unwrap()
        })
        .collect()
}

#[test]
fn render_string_constructor_is_transactionally_validated() {
    assert_eq!(
        encode_render_strings("probe-source", "*probe-target").unwrap(),
        b"probe-source\0*probe-target\0"
    );
    assert!(encode_render_strings("bad\0source", "target").is_err());
}

#[test]
fn combined_property_probe_maps_proven_optional_semantics() {
    let mask = AppearanceOptionalMask::from_raw(0x02cc);
    let mut core = vec![0; 34];
    core.extend_from_slice(&mask.raw().to_le_bytes());
    core.push(9);
    core.extend_from_slice(&encode_pixel_position(5, -4, 0, 0));
    core.extend_from_slice(&[0x12, 0x34, 0x56, 0x7f]);
    core.extend_from_slice(&3i16.to_le_bytes());
    let semantic = decode_appearance_optional_fields(&core)
        .unwrap()
        .into_iter()
        .map(|field| field.semantic().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(semantic[0], AppearanceOptionalSemantic::Invisibility(9));
    assert_eq!(
        semantic[1],
        AppearanceOptionalSemantic::PixelPosition {
            pixel_x: 5,
            pixel_y: -4,
            pixel_w: 0,
            pixel_z: 0,
        }
    );
    assert_eq!(
        semantic[2],
        AppearanceOptionalSemantic::ColorAlpha([0x12, 0x34, 0x56, 0x7f])
    );
    assert_eq!(semantic[3], AppearanceOptionalSemantic::Plane(3));
}

#[test]
fn generic_filter_sequence_finds_exact_record_boundaries() {
    let sequence_data =
        hex("0201010000000001000040400301000000001f00008040abcdefff00000040000080bf00000000");
    let sequence = decode_icon_filter_sequence(&sequence_data).unwrap();
    assert_eq!(sequence.count, 2);
    assert_eq!(sequence.records[0].filter_type, 1);
    assert_eq!(
        sequence.records[0].filter_kind(),
        AppearanceFilterType::Blur
    );
    assert_eq!(sequence.records[0].parameter_mask, 1);
    assert_eq!(sequence.records[0].encoded.len(), 11);
    assert_eq!(sequence.records[1].filter_type, 3);
    assert_eq!(
        sequence.records[1].filter_kind(),
        AppearanceFilterType::DropShadow
    );
    assert_eq!(sequence.records[1].parameter_mask, 0x1f);
    assert_eq!(sequence.encoded, sequence_data);

    for end in 0..sequence_data.len() {
        assert!(decode_icon_filter_sequence(&sequence_data[..end]).is_err());
    }
}

#[test]
fn specialized_filter_decoders_reject_contradictory_parameter_masks() {
    let mut blur = hex("8008000001010100000000010000803f");
    blur[11] = 2;
    assert!(decode_single_blur_filter(&blur).is_err());

    let mut outline = hex("8008000001020100000000230000803f112233ff0000");
    outline[11] = 0x22;
    assert!(decode_single_outline_filter(&outline).is_err());
}

#[test]
fn headless_filter_matrix_maps_every_emitted_516_filter_type() {
    let expected = [
        (1, AppearanceFilterType::Blur),
        (2, AppearanceFilterType::Outline),
        (3, AppearanceFilterType::DropShadow),
        (4, AppearanceFilterType::Layer),
        (5, AppearanceFilterType::Wave),
        (6, AppearanceFilterType::Ripple),
        (7, AppearanceFilterType::Alpha),
        (8, AppearanceFilterType::Displacement),
        (9, AppearanceFilterType::ColorMatrix),
        (10, AppearanceFilterType::RadialBlur),
        (11, AppearanceFilterType::AngularBlur),
        (12, AppearanceFilterType::Rays),
        (13, AppearanceFilterType::GaussianBlur),
        (14, AppearanceFilterType::Bloom),
    ];
    for (filter_type, kind) in expected {
        let encoded = [1, filter_type, 0, 0, 0, 0, 0, 0, 0];
        let sequence = decode_icon_filter_sequence(&encoded).unwrap();
        assert_eq!(sequence.records[0].filter_kind(), kind);
    }
}

#[test]
fn retained_headless_filter_frames_decode_to_the_complete_type_set() {
    let capture = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../captures/headless-filter-type-matrix-516.1687/capture.headless.txt"
    ))
    .unwrap();
    let mut observed = Vec::new();
    for line in capture
        .lines()
        .filter(|line| line.starts_with("type=0x0026"))
    {
        let encoded = line.split(" hex=").nth(1).unwrap();
        let payload = hex(encoded);
        let description = decode_appearance_description(&payload).unwrap();
        if description.appearance_id < 6 {
            continue;
        }
        let filter = decode_appearance_optional_fields(description.core_data)
            .unwrap()
            .into_iter()
            .find(|field| field.bit == 0x0800)
            .unwrap();
        observed.push(decode_icon_filter_sequence(filter.encoded).unwrap().records[0].filter_type);
    }
    assert_eq!(
        observed,
        vec![7, 11, 14, 1, 9, 8, 3, 13, 4, 2, 10, 12, 6, 5]
    );
}

#[test]
fn retained_constraint_values_preserve_floats_and_clamp_flags() {
    let wave_negative = hex("010501000000003d000040c00000000000000000000080c00000");
    let decoded = decode_icon_filter_sequence(&wave_negative).unwrap();
    assert_eq!(decoded.records[0].filter_kind(), AppearanceFilterType::Wave);
    assert_eq!(decoded.records[0].parameter_mask, 0x003d);
    assert_eq!(
        validate_known_filter_numeric_safety(&decoded.records[0]).unwrap(),
        AppearanceFilterNumericValidation::ValidatedKnownTypeAndMask
    );
    assert_eq!(
        f32::from_le_bytes(decoded.records[0].parameters[0..4].try_into().unwrap()),
        -3.0
    );
    assert_eq!(&decoded.records[0].parameters[16..18], &[0, 0]);

    let outline_high_flags = hex("010201000000002300000040123456ffffff");
    let decoded = decode_icon_filter_sequence(&outline_high_flags).unwrap();
    assert_eq!(&decoded.records[0].parameters[8..10], &[0xff, 0xff]);
}

#[test]
fn producer_numeric_validation_accepts_infinity_but_rejects_nan() {
    let infinity = hex("0101010000000001000000807f");
    let decoded = decode_icon_filter_sequence(&infinity).unwrap();
    assert_eq!(
        validate_known_filter_numeric_safety(&decoded.records[0]).unwrap(),
        AppearanceFilterNumericValidation::ValidatedKnownTypeAndMask
    );
    let mut nan = infinity;
    nan[8..12].copy_from_slice(&f32::NAN.to_le_bytes());
    let decoded = decode_icon_filter_sequence(&nan).unwrap();
    assert!(validate_known_filter_numeric_safety(&decoded.records[0]).is_err());
}

#[test]
fn filter_sequence_does_not_hide_later_appearance_fields() {
    let mask = AppearanceOptionalMask::from_raw(0x1880);
    let filter = hex("01010100000000010000803f");
    let mut core = vec![0; 34];
    core.extend_from_slice(&mask.raw().to_le_bytes());
    core.extend_from_slice(&filter);
    core.extend_from_slice(b"render-source\0render-target\0");
    let fields = decode_appearance_optional_fields(&core).unwrap();
    assert_eq!(fields.len(), 2);
    assert_eq!(fields[0].bit, 0x0800);
    assert_eq!(fields[0].encoded, filter);
    assert_eq!(fields[1].bit, 0x1000);
    assert_eq!(
        encode_appearance_optional_fields(mask, &fields).unwrap(),
        &core[34..]
    );
}

#[test]
fn optional_mask_distinguishes_one_and_four_byte_forms() {
    let mut one_byte = vec![0; 35];
    one_byte[34] = 0x60;
    let mask = decode_appearance_optional_mask(&one_byte).unwrap();
    assert_eq!(mask.raw(), 0x60);
    assert_eq!(mask.encoded_len(), 1);
    assert!(mask.contains(AppearanceOptionalMask::TRANSFORM));
    assert!(mask.contains(AppearanceOptionalMask::COLOR_ALPHA));

    let mut extended = vec![0; 38];
    extended[34] = 0xe0;
    extended[35] = 0x02;
    let mask = decode_appearance_optional_mask(&extended).unwrap();
    assert_eq!(mask.raw(), 0x02e0);
    assert_eq!(mask.encoded_len(), 4);
    assert!(mask.contains(AppearanceOptionalMask::EXTENDED_ENCODING));

    assert!(decode_appearance_optional_mask(&extended[..35]).is_err());
}

#[test]
fn fixed_optional_records_round_trip_in_client_read_order() {
    let mask = AppearanceOptionalMask::from_raw(0x795);
    let mut core = vec![0; 34];
    core.extend_from_slice(&mask.raw().to_le_bytes());
    core.push(7);
    core.push(8);
    core.extend_from_slice(&1.5f32.to_le_bytes());
    core.extend_from_slice(&[0x11, 0x22, 0x33, 0x44]);
    core.extend_from_slice(&[0x55; 79]);

    let fields = decode_appearance_optional_fields(&core).unwrap();
    assert_eq!(
        fields.iter().map(|field| field.bit).collect::<Vec<_>>(),
        [1, 4, 0x10, 0x100, 0x200, 0x400]
    );
    assert_eq!(
        encode_appearance_optional_fields(mask, &fields).unwrap(),
        &core[34..]
    );
}

#[test]
fn transform_and_filter_variants_are_available_through_public_api() {
    let core = hex(concat!(
        "6d000020002000000000000204000000000001ffff0000000000000000000040400020",
        "0000803f000000000000a040000000000000803f000080c0"
    ));
    assert_eq!(
        decode_icon_transform(&core).unwrap(),
        [1.0, 0.0, 5.0, 0.0, 1.0, -4.0]
    );

    let blur = hex("8008000001010100000000010000803f");
    assert_eq!(decode_single_blur_filter(&blur).unwrap().size, 1.0);
    let header = decode_icon_filter_header(&blur).unwrap();
    assert_eq!(encode_icon_filter_block(header), blur);

    let outline = hex("8008000001020100000000230000803f112233ff0000");
    let decoded = decode_single_outline_filter(&outline).unwrap();
    assert_eq!(decoded.color, [0x11, 0x22, 0x33]);
    assert_eq!(decoded.alpha, 0xff);
}
