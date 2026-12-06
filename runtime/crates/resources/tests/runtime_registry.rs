use flate2::{write::ZlibEncoder, Compression};
use rustydream_resources::runtime::{
    parse_dmi, GeneratedIconRequest, RegistryError, ResourceLimits, ResourceReference,
    ResourceRegistry,
};
use rustydream_resources::{encode_rsc, ResourceId, RscRecord, RscResource};
use std::io::Write;

fn png_chunk(kind: &[u8; 4], data: &[u8], output: &mut Vec<u8>) {
    output.extend_from_slice(&(data.len() as u32).to_be_bytes());
    output.extend_from_slice(kind);
    output.extend_from_slice(data);
    // The runtime parser intentionally leaves PNG validation/decoding to the
    // image layer; a checksum is still structurally present in this fixture.
    output.extend_from_slice(&0_u32.to_be_bytes());
}

fn dmi_bytes(compressed: bool) -> Vec<u8> {
    let description = b"# BEGIN DMI\nversion = 4.0\nwidth = 32\nheight = 32\nstate = \"idle\"\ndirs = 4\nframes = 2\ndelay = 1,2\ncustom = retained\nstate = \"walk\"\nmovement = 1\n# END DMI\n";
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    if compressed {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(description).unwrap();
        let mut data = b"Description\0\0".to_vec();
        data.extend_from_slice(&encoder.finish().unwrap());
        png_chunk(b"zTXt", &data, &mut png);
    } else {
        let mut data = b"Description\0".to_vec();
        data.extend_from_slice(description);
        png_chunk(b"tEXt", &data, &mut png);
    }
    png_chunk(b"IEND", &[], &mut png);
    png
}

#[test]
fn parses_text_and_compressed_dmi_metadata_losslessly() {
    for bytes in [dmi_bytes(false), dmi_bytes(true)] {
        let metadata = parse_dmi(&bytes, ResourceLimits::default()).unwrap();
        assert_eq!(metadata.version.as_deref(), Some("4.0"));
        assert_eq!((metadata.width, metadata.height), (Some(32), Some(32)));
        let idle = metadata.state("idle").unwrap();
        assert_eq!((idle.directions, idle.frames), (4, 2));
        assert_eq!(idle.delays, [1.0, 2.0]);
        assert_eq!(idle.unknown["custom"], "retained");
        assert!(metadata.state("walk").unwrap().movement);
        assert!(metadata.raw_description.contains("# BEGIN DMI"));
    }
}

#[test]
fn registry_deduplicates_content_and_retains_all_paths() {
    let mut registry = ResourceRegistry::new(ResourceLimits::default());
    let bytes = b"same bytes".to_vec();
    let first = registry
        .insert_generated("icons/a.png", bytes.clone())
        .unwrap();
    let second = registry
        .insert_generated("icons/b.png", bytes.clone())
        .unwrap();
    assert_eq!(first, second);
    assert_eq!(registry.len(), 1);
    assert_eq!(registry.total_bytes(), bytes.len());
    assert_eq!(registry.get(first).unwrap().bytes, bytes);
    assert_eq!(
        registry.manifest().entries[0].logical_paths,
        ["icons/a.png", "icons/b.png"]
    );
}

#[test]
fn import_is_atomic_and_preserves_rsc_metadata_and_invalid_slots() {
    let good = RscResource {
        resource_type: 6,
        unique_id: 42,
        archive_timestamp: 100,
        original_timestamp: 90,
        name: "sound/test.ogg",
        data: b"ogg bytes",
    };
    let archive = encode_rsc(&[
        RscRecord::Invalid(b"opaque deleted slot"),
        RscRecord::Resource(good),
    ])
    .unwrap();
    let mut registry = ResourceRegistry::new(ResourceLimits::default());
    let report = registry.import_rsc(&archive).unwrap();
    assert_eq!(report.invalid_records, [b"opaque deleted slot".to_vec()]);
    let resource = registry.get_path("sound/test.ogg").unwrap();
    assert_eq!(resource.bytes, b"ogg bytes");
    let provenance = resource.provenance.unwrap();
    assert_eq!(
        (provenance.resource_type, provenance.compiler_unique_id),
        (6, 42)
    );

    registry
        .insert_generated("conflict.dat", b"old".to_vec())
        .unwrap();
    let conflicting = RscResource {
        name: "conflict.dat",
        data: b"new",
        ..good
    };
    let archive =
        encode_rsc(&[RscRecord::Resource(good), RscRecord::Resource(conflicting)]).unwrap();
    let before = registry.manifest();
    assert!(matches!(
        registry.import_rsc(&archive),
        Err(RegistryError::PathConflict { .. })
    ));
    assert_eq!(registry.manifest(), before);
}

#[test]
fn delivery_plan_is_bounded_deterministic_and_dependency_first() {
    let mut registry = ResourceRegistry::new(ResourceLimits::default());
    let icon = registry
        .insert_generated("icon.dmi", dmi_bytes(false))
        .unwrap();
    let generated = registry
        .insert_generated("generated/icon.png", vec![7; 10])
        .unwrap();
    registry.register_dependency(generated, icon).unwrap();
    let plan = registry.plan_delivery([generated], 4).unwrap();
    assert_eq!(plan.resources, [icon, generated]);
    assert_eq!(
        plan.total_bytes,
        registry.get(icon).unwrap().bytes.len() + 10
    );
    assert_eq!(
        plan.chunks
            .iter()
            .filter(|chunk| chunk.id == generated)
            .map(|chunk| chunk.range.clone())
            .collect::<Vec<_>>(),
        [0..4, 4..8, 8..10]
    );
    for chunk in &plan.chunks {
        assert!(chunk.range.end <= registry.get(chunk.id).unwrap().bytes.len());
    }
    assert_eq!(
        registry
            .get(icon)
            .unwrap()
            .dmi
            .as_ref()
            .unwrap()
            .state("idle")
            .unwrap()
            .frames,
        2
    );
}

#[test]
fn rejects_limits_conflicts_bad_paths_and_cycles_without_losing_bytes() {
    let limits = ResourceLimits {
        max_resource_bytes: 4,
        ..ResourceLimits::default()
    };
    let mut registry = ResourceRegistry::new(limits);
    assert!(matches!(
        registry.insert_generated("large", vec![0; 5]),
        Err(RegistryError::LimitExceeded { .. })
    ));
    assert!(matches!(
        registry.insert_generated("../escape", vec![]),
        Err(RegistryError::InvalidPath(_))
    ));

    let a = registry.insert_generated("a", vec![1]).unwrap();
    assert!(matches!(
        registry.insert_generated("a", vec![2]),
        Err(RegistryError::PathConflict { .. })
    ));
    let b = registry.insert_generated("b", vec![2]).unwrap();
    registry.register_dependency(a, b).unwrap();
    registry.register_dependency(b, a).unwrap();
    assert!(matches!(
        registry.plan_delivery([a], 1),
        Err(RegistryError::DependencyCycle(_))
    ));
    assert_eq!(registry.get(a).unwrap().bytes, [1]);
}

#[test]
fn content_identifier_is_independent_of_registration_order() {
    let bytes = b"stable identity".to_vec();
    let expected = ResourceId::from_bytes(&bytes);
    let mut left = ResourceRegistry::new(ResourceLimits::default());
    let mut right = ResourceRegistry::new(ResourceLimits::default());
    left.insert_generated("z", vec![1]).unwrap();
    assert_eq!(
        left.insert_generated("target", bytes.clone()).unwrap(),
        expected
    );
    assert_eq!(right.insert_generated("target", bytes).unwrap(), expected);
}

#[test]
fn indexes_metadata_from_retained_real_dmi_archive() {
    let mut registry = ResourceRegistry::new(ResourceLimits::default());
    let report = registry
        .import_rsc(include_bytes!("../../../resource_dmi_probe.rsc"))
        .unwrap();
    assert_eq!(report.resources.len(), 1);
    let resource = registry.get(report.resources[0]).unwrap();
    let metadata = resource.dmi.as_ref().expect("captured DMI metadata");
    assert!(metadata.width.is_some());
    assert!(metadata.height.is_some());
    assert!(!metadata.states.is_empty());
    assert_eq!(
        resource.bytes,
        registry.get_path(&resource.logical_path).unwrap().bytes
    );
}

#[test]
fn generated_resource_revisions_are_immutable_by_id_and_archive_paths_are_protected() {
    let mut registry = ResourceRegistry::new(ResourceLimits::default());
    let old = registry
        .insert_generated("runtime/icon.dmi", b"first".to_vec())
        .unwrap();
    let update = registry
        .replace_generated("runtime/icon.dmi", b"second".to_vec())
        .unwrap();
    assert_eq!(update.previous, Some(old));
    assert!(update.changed);
    assert_eq!(registry.get(old).unwrap().bytes, b"first");
    assert_eq!(registry.get(update.current).unwrap().bytes, b"second");
    assert_eq!(
        registry.id_for_path("runtime/icon.dmi"),
        Some(update.current)
    );

    let archive = encode_rsc(&[RscRecord::Resource(RscResource {
        resource_type: 0,
        unique_id: 1,
        archive_timestamp: 2,
        original_timestamp: 3,
        name: "archive/icon.dmi",
        data: b"compiler",
    })])
    .unwrap();
    registry.import_rsc(&archive).unwrap();
    assert!(matches!(
        registry.replace_generated("archive/icon.dmi", b"mutation".to_vec()),
        Err(RegistryError::ImmutablePath(_))
    ));
}

#[test]
fn generated_icon_boundary_caches_by_operation_parameters_and_ordered_inputs() {
    let mut registry = ResourceRegistry::new(ResourceLimits::default());
    let base = registry
        .insert_generated("icons/base.dmi", b"base".to_vec())
        .unwrap();
    let overlay = registry
        .insert_generated("icons/overlay.dmi", b"overlay".to_vec())
        .unwrap();
    let request = GeneratedIconRequest {
        operation: "blend".to_owned(),
        parameters: b"mode=overlay;x=2;y=3".to_vec(),
        inputs: vec![
            ResourceReference::Path("icons/base.dmi".to_owned()),
            ResourceReference::Id(overlay),
        ],
    };
    let plan = registry.prepare_generated_icon(&request).unwrap();
    assert_eq!(plan.inputs, [base, overlay]);
    assert_eq!(plan.cached, None);
    let update = registry
        .commit_generated_icon(&plan, "runtime/blended.dmi", b"rendered png".to_vec())
        .unwrap();
    let cached = registry.prepare_generated_icon(&request).unwrap();
    assert_eq!(cached.cached, Some(update.current));

    // A cache hit can bind the immutable cached result to another generated
    // path without rerendering or copying semantics leaking to the protocol.
    let alias = registry
        .commit_generated_icon(&cached, "runtime/second-name.dmi", Vec::new())
        .unwrap();
    assert_eq!(alias.current, update.current);
    assert_eq!(registry.get(alias.current).unwrap().bytes, b"rendered png");

    let reversed = GeneratedIconRequest {
        inputs: vec![ResourceReference::Id(overlay), ResourceReference::Id(base)],
        ..request
    };
    assert_ne!(
        registry
            .prepare_generated_icon(&reversed)
            .unwrap()
            .cache_key,
        cached.cache_key
    );
}

#[test]
fn appearance_dependency_closure_is_deterministic_for_mixed_references() {
    let mut registry = ResourceRegistry::new(ResourceLimits::default());
    let shared = registry
        .insert_generated("shared.png", vec![1, 2, 3])
        .unwrap();
    let icon = registry
        .insert_generated("icon.dmi", vec![4, 5, 6, 7, 8])
        .unwrap();
    let sound = registry.insert_generated("sound.ogg", vec![9, 10]).unwrap();
    registry.register_dependency(icon, shared).unwrap();
    registry.register_dependency(sound, shared).unwrap();

    let first = registry
        .resolve_appearance_dependencies(
            [
                ResourceReference::Path("sound.ogg".to_owned()),
                ResourceReference::Id(icon),
                ResourceReference::Id(icon),
            ],
            2,
        )
        .unwrap();
    let second = registry
        .resolve_appearance_dependencies(
            [
                ResourceReference::Id(icon),
                ResourceReference::Path("sound.ogg".to_owned()),
            ],
            2,
        )
        .unwrap();
    assert_eq!(first, second);
    assert_eq!(
        first.resources.iter().filter(|id| **id == shared).count(),
        1
    );
    assert!(
        first.resources.iter().position(|id| *id == shared).unwrap()
            < first.resources.iter().position(|id| *id == icon).unwrap()
    );
    assert!(matches!(
        registry
            .resolve_appearance_dependencies([ResourceReference::Path("missing".to_owned())], 2),
        Err(RegistryError::MissingPath(_))
    ));
}
