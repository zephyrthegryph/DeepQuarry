use rustydream_resources::icon::{
    commit_generated_decoded_icon, commit_generated_icon, decode_icon, decode_png, encode_png,
    BlendMode, DmiDirection, FlipAxis, IconImage, IconLimits, QuarterTurn,
};
use rustydream_resources::runtime::{
    GeneratedIconRequest, ResourceLimits, ResourceReference, ResourceRegistry,
};

fn image(width: u32, height: u32, pixels: &[[u8; 4]]) -> IconImage {
    IconImage::new(
        width,
        height,
        pixels.iter().flatten().copied().collect(),
        IconLimits::default(),
    )
    .unwrap()
}

fn synthetic_dmi() -> Vec<u8> {
    let pixels = [
        [255, 0, 0, 255],
        [0, 255, 0, 255],
        [0, 0, 255, 255],
        [255, 255, 0, 255],
        [10, 20, 30, 255],
        [40, 50, 60, 255],
        [70, 80, 90, 255],
        [100, 110, 120, 255],
        [130, 140, 150, 255],
        [160, 170, 180, 255],
        [190, 200, 210, 255],
        [220, 230, 240, 255],
    ];
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, 4, 3);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .add_text_chunk(
                "Description".to_owned(),
                "# BEGIN DMI\nversion = 4.0\nwidth = 2\nheight = 1\nstate = \"idle\"\ndirs = 4\nframes = 1\nstate = \"blink\"\ndirs = 1\nframes = 2\ndelay = 1,2\n# END DMI\n".to_owned(),
            )
            .unwrap();
        let mut writer = encoder.write_header().unwrap();
        writer
            .write_image_data(&pixels.iter().flatten().copied().collect::<Vec<_>>())
            .unwrap();
    }
    bytes
}

#[test]
fn png_round_trip_and_nearest_crop_flip_turn_are_pixel_exact() {
    let source = image(
        2,
        2,
        &[
            [1, 2, 3, 255],
            [4, 5, 6, 255],
            [7, 8, 9, 255],
            [10, 11, 12, 255],
        ],
    );
    let encoded = encode_png(&source, IconLimits::default()).unwrap();
    assert_eq!(decode_png(&encoded, IconLimits::default()).unwrap(), source);
    assert_eq!(
        source
            .crop(1, 0, 1, 2, IconLimits::default())
            .unwrap()
            .rgba(),
        &[4, 5, 6, 255, 10, 11, 12, 255]
    );
    assert_eq!(
        source
            .scale_nearest(4, 2, IconLimits::default())
            .unwrap()
            .rgba(),
        &[
            1, 2, 3, 255, 1, 2, 3, 255, 4, 5, 6, 255, 4, 5, 6, 255, 7, 8, 9, 255, 7, 8, 9, 255, 10,
            11, 12, 255, 10, 11, 12, 255,
        ]
    );
    assert_eq!(
        source.flip(FlipAxis::Horizontal).pixel(0, 0),
        source.pixel(1, 0)
    );
    let clockwise = source
        .turn(QuarterTurn::Clockwise, IconLimits::default())
        .unwrap();
    assert_eq!(clockwise.pixel(0, 0), source.pixel(0, 1));
    assert_eq!(clockwise.pixel(1, 0), source.pixel(0, 0));
}

#[test]
fn insert_blend_and_color_mapping_are_pixel_exact_and_clipped() {
    let mut destination = image(2, 1, &[[100, 0, 0, 255], [9, 9, 9, 255]]);
    let half_green = image(1, 1, &[[0, 100, 0, 128]]);
    destination.blend(&half_green, 0, 0, BlendMode::Overlay);
    assert_eq!(destination.pixel(0, 0), Some([50, 50, 0, 255]));
    let opaque = image(2, 1, &[[1, 2, 3, 4], [5, 6, 7, 8]]);
    destination.insert(&opaque, 1, 0);
    assert_eq!(destination.pixel(1, 0), Some([1, 2, 3, 4]));
    destination.map_colors(&[([1, 2, 3, 4], [20, 30, 40, 50])]);
    assert_eq!(destination.pixel(1, 0), Some([20, 30, 40, 50]));

    let mut arithmetic = image(1, 1, &[[100, 200, 50, 255]]);
    arithmetic.blend(&image(1, 1, &[[200, 100, 100, 255]]), 0, 0, BlendMode::Add);
    assert_eq!(arithmetic.pixel(0, 0), Some([255, 255, 150, 255]));
}

#[test]
fn dmi_state_direction_frame_regions_address_the_sheet() {
    let mut registry = ResourceRegistry::new(ResourceLimits::default());
    let id = registry
        .insert_generated("synthetic.dmi", synthetic_dmi())
        .unwrap();
    let decoded = decode_icon(&registry, id, IconLimits::default()).unwrap();
    assert!(decoded.source_dmi.is_some());
    let west = decoded
        .frame("idle", DmiDirection::West, 0, IconLimits::default())
        .unwrap();
    assert_eq!((west.width(), west.height()), (2, 1));
    assert_eq!(west.pixel(0, 0), Some([70, 80, 90, 255]));
    let blink = decoded
        .frame_region("blink", DmiDirection::South, 1)
        .unwrap();
    assert_eq!((blink.x, blink.y, blink.width, blink.height), (2, 2, 2, 1));
    assert_eq!(blink.delay, Some(2.0));
}

#[test]
fn generated_icon_output_commits_as_immutable_cached_png() {
    let mut registry = ResourceRegistry::new(ResourceLimits::default());
    let source = registry
        .insert_generated("source.dmi", synthetic_dmi())
        .unwrap();
    let request = GeneratedIconRequest {
        operation: "crop".to_owned(),
        parameters: [0_u32, 0, 2, 1]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect(),
        inputs: vec![ResourceReference::Id(source)],
    };
    let plan = registry.prepare_generated_icon(&request).unwrap();
    let decoded = decode_icon(&registry, source, IconLimits::default()).unwrap();
    let frame = decoded
        .frame("idle", DmiDirection::South, 0, IconLimits::default())
        .unwrap();
    let update = commit_generated_icon(
        &mut registry,
        &plan,
        "generated/crop.png",
        &frame,
        IconLimits::default(),
    )
    .unwrap();
    assert_eq!(
        registry.prepare_generated_icon(&request).unwrap().cached,
        Some(update.current)
    );
    let stored = decode_icon(&registry, update.current, IconLimits::default()).unwrap();
    assert_eq!(stored.image, frame);
    assert_eq!(stored.source_dmi, None);
}

#[test]
fn retained_real_dmi_decodes_and_exposes_bounded_frames() {
    let mut registry = ResourceRegistry::new(ResourceLimits::default());
    let report = registry
        .import_rsc(include_bytes!("../../../resource_dmi_probe.rsc"))
        .unwrap();
    let decoded = decode_icon(&registry, report.resources[0], IconLimits::default()).unwrap();
    let metadata = decoded.source_dmi.as_ref().unwrap();
    let state = &metadata.states[0];
    let frame = decoded
        .frame(&state.name, DmiDirection::South, 0, IconLimits::default())
        .unwrap();
    assert_eq!(frame.width(), metadata.width.unwrap());
    assert_eq!(frame.height(), metadata.height.unwrap());
    assert_eq!(
        frame.rgba().len(),
        frame.width() as usize * frame.height() as usize * 4
    );
}

#[test]
fn whole_sheet_generated_dmi_retains_source_metadata_and_pixels() {
    let mut registry = ResourceRegistry::new(ResourceLimits::default());
    let source = registry
        .insert_generated("source-sheet.dmi", synthetic_dmi())
        .unwrap();
    let mut decoded = decode_icon(&registry, source, IconLimits::default()).unwrap();
    decoded
        .image
        .map_colors(&[([255, 0, 0, 255], [9, 8, 7, 255])]);
    let request = GeneratedIconRequest {
        operation: "map_colors".to_owned(),
        parameters: vec![255, 0, 0, 255, 9, 8, 7, 255],
        inputs: vec![ResourceReference::Id(source)],
    };
    let plan = registry.prepare_generated_icon(&request).unwrap();
    let update = commit_generated_decoded_icon(
        &mut registry,
        &plan,
        "generated/recolored.dmi",
        &decoded,
        IconLimits::default(),
    )
    .unwrap();
    let restored = decode_icon(&registry, update.current, IconLimits::default()).unwrap();
    assert_eq!(restored.image.pixel(0, 0), Some([9, 8, 7, 255]));
    assert_eq!(restored.source_dmi, decoded.source_dmi);
    assert_eq!(
        restored
            .frame_region("blink", DmiDirection::South, 1)
            .unwrap()
            .delay,
        Some(2.0)
    );
}

#[test]
fn limits_and_invalid_buffers_fail_before_allocation_or_mutation() {
    let limits = IconLimits {
        max_dimension: 2,
        max_pixels: 4,
        max_encoded_bytes: 1024,
    };
    assert!(IconImage::new(3, 1, vec![0; 12], limits).is_err());
    assert!(IconImage::new(1, 1, vec![0; 3], limits).is_err());
    let source = image(1, 1, &[[0, 0, 0, 0]]);
    assert!(source.scale_nearest(3, 1, limits).is_err());
}
