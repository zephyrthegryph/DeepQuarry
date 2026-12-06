use rustydream_protocol::{
    resources::{
        RESOURCE_COMPRESSED_CHUNK_MAX, ResourceRequest,
        decode_compressed_resource_metadata_payload, decode_large_server_frame,
        decode_resource_content_payload,
    },
    transport::decode_encrypted_server_frame,
};
use rustydream_resources::runtime::{
    ResourceChunk, ResourceDeliveryPlan, ResourceLimits, ResourceReference, ResourceRegistry,
};
use rustydream_server::{ResourceServeState, resource_registry::RegistryDeliveryAdapter};

fn synthetic() -> (
    ResourceRegistry,
    rustydream_resources::ResourceId,
    rustydream_resources::ResourceId,
) {
    let mut registry = ResourceRegistry::new(ResourceLimits::default());
    let texture = registry
        .insert_generated("icons/shared.png", vec![1, 2, 3, 4, 5])
        .unwrap();
    let icon = registry
        .insert_generated("icons/player.dmi", vec![6, 7, 8, 9, 10, 11, 12])
        .unwrap();
    registry.register_dependency(icon, texture).unwrap();
    (registry, texture, icon)
}

#[test]
fn adapter_preserves_delivery_order_dependencies_chunks_and_stable_ids() {
    let (registry, texture, icon) = synthetic();
    let plan = registry
        .resolve_appearance_dependencies(
            [ResourceReference::Path("icons/player.dmi".to_owned())],
            3,
        )
        .unwrap();
    let adapter = RegistryDeliveryAdapter::from_plan(&registry, &plan).unwrap();
    assert_eq!(adapter.total_bytes(), 12);
    assert_eq!(adapter.registration_for(texture), Some(0));
    assert_eq!(adapter.registration_for(icon), Some(1));
    assert_eq!(adapter.bindings()[1].dependencies, [0]);
    assert_eq!(adapter.bindings()[0].planned_chunks, [0..3, 3..5]);
    assert_eq!(adapter.bindings()[1].planned_chunks, [0..3, 3..6, 6..7]);

    let advertisements = adapter.advertisements();
    let table = adapter.registration_table().unwrap();
    for (index, registered) in table.iter() {
        assert_eq!(registered.id(), advertisements[index as usize].resource_id);
        assert_eq!(
            registered.resource_type(),
            advertisements[index as usize].resource_type
        );
        assert_eq!(
            registered.name(),
            adapter.bindings()[index as usize].logical_path
        );
    }

    // The same registry closure produces exactly the same session ids.
    let rebuilt = RegistryDeliveryAdapter::from_plan(&registry, &plan).unwrap();
    assert_eq!(rebuilt.advertisements(), advertisements);
    assert_eq!(rebuilt.bindings(), adapter.bindings());
}

#[test]
fn adapted_table_uses_existing_session_resource_encoder() {
    let (registry, _, icon) = synthetic();
    let plan = registry.plan_delivery([icon], 4).unwrap();
    let adapter = RegistryDeliveryAdapter::from_plan(&registry, &plan).unwrap();
    let table = adapter.registration_table().unwrap();
    let registration = adapter.registration_for(icon).unwrap();
    let resource = table.get(registration).unwrap();
    let mut session = ResourceServeState::new(registration);
    let encoded = session
        .encode_selection(registration, resource, 0x1234_5678)
        .unwrap();
    assert!(!encoded.is_empty());
}

#[test]
fn adapter_rejects_incomplete_or_forged_plans() {
    let (registry, texture, icon) = synthetic();
    let omitted_dependency = ResourceDeliveryPlan {
        resources: vec![icon],
        chunks: vec![ResourceChunk {
            id: icon,
            range: 0..7,
        }],
        total_bytes: 7,
    };
    assert!(RegistryDeliveryAdapter::from_plan(&registry, &omitted_dependency).is_err());

    let bad_partition = ResourceDeliveryPlan {
        resources: vec![texture],
        chunks: vec![ResourceChunk {
            id: texture,
            range: 1..5,
        }],
        total_bytes: 5,
    };
    assert!(RegistryDeliveryAdapter::from_plan(&registry, &bad_partition).is_err());
}

#[test]
fn active_snapshot_survives_generated_path_mutation() {
    let (mut registry, _, icon) = synthetic();
    let plan = registry.plan_delivery([icon], 4).unwrap();
    let adapter = RegistryDeliveryAdapter::from_plan(&registry, &plan).unwrap();
    let old_wire_id = adapter.advertisements()[1].resource_id;
    registry
        .replace_generated("icons/player.dmi", b"new icon bytes".to_vec())
        .unwrap();

    let table = adapter.registration_table().unwrap();
    assert_eq!(table.get(1).unwrap().id(), old_wire_id);
    assert_eq!(adapter.total_bytes(), 12);
}

#[test]
fn imported_binary_uses_existing_compiler_transform_and_chunk_encoder() {
    let mut registry = ResourceRegistry::new(ResourceLimits::default());
    let report = registry
        .import_rsc(include_bytes!("../../../resource_dmi_probe.rsc"))
        .unwrap();
    let content_id = report.resources[0];
    let plan = registry.plan_delivery([content_id], 32 * 1024).unwrap();
    let adapter = RegistryDeliveryAdapter::from_plan(&registry, &plan).unwrap();
    let table = adapter.registration_table().unwrap();
    let resource = table.get(0).unwrap();
    let key = 0x5488_e1c8;
    let mut session = ResourceServeState::new(0);
    let metadata_frame = session.encode_selection(0, resource, key).unwrap();
    let (_, metadata, tail) =
        decode_encrypted_server_frame(&metadata_frame, key, 64 * 1024).unwrap();
    assert!(tail.is_empty());
    let metadata = decode_compressed_resource_metadata_payload(&metadata).unwrap();
    let content_frame = session
        .encode_request(
            0,
            resource,
            ResourceRequest::for_part(metadata.header.transfer_id, 1),
            key,
        )
        .unwrap();
    let (_, content, _) =
        decode_large_server_frame(&content_frame, key, RESOURCE_COMPRESSED_CHUNK_MAX + 64).unwrap();
    assert!(
        !decode_resource_content_payload(&content)
            .unwrap()
            .content
            .is_empty()
    );
}
