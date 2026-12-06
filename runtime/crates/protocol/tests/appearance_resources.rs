use rustydream_protocol::{
    packet::{OutboundServerBuilder, OutboundServerError, RawPacket, ServerPacket, kind},
    world::decode_appearance_icon_sections,
};

fn appearance(description: &str, resource_index: u32, state: &str) -> Vec<u8> {
    let mut payload = 7_u32.to_le_bytes().to_vec();
    payload.extend_from_slice(b"fixture\0");
    payload.extend_from_slice(description.as_bytes());
    payload.push(0);
    payload.extend_from_slice(&resource_index.to_le_bytes());
    payload.extend_from_slice(state.as_bytes());
    payload.push(0);
    payload.extend_from_slice(&[0; 36]);
    payload
}

#[test]
fn appearance_header_splits_description_resource_index_and_state() {
    let absent_bytes = appearance("", 0xffff, "");
    let absent = decode_appearance_icon_sections(&absent_bytes).unwrap();
    assert_eq!(absent.description, "");
    assert_eq!(absent.icon_resource_index(), None);

    let present_bytes = appearance("examined", 0, "red");
    let present = decode_appearance_icon_sections(&present_bytes).unwrap();
    assert_eq!(present.description, "examined");
    assert_eq!(present.icon_resource_index(), Some(0));
    assert_eq!(present.icon_state, "red");
}

#[test]
fn outbound_appearance_requires_prior_resource_registration() {
    let bytes = appearance("examined", 3, "red");
    let packet = ServerPacket::decode(kind::server::APPEARANCE, &bytes).unwrap();
    let mut builder = OutboundServerBuilder::new();

    assert_eq!(
        builder.encode(&packet),
        Err(OutboundServerError::UnregisteredResource {
            registration_index: 3,
        })
    );
    assert!(!builder.is_resource_registered(3));

    let resource_bytes = [
        3, 0, 0, 0, b'i', b'c', b'o', b'n', b'.', b'd', b'm', b'i', 0,
    ];
    let resource = ServerPacket::decode(kind::server::RESOURCE_NAME, &resource_bytes).unwrap();
    let encoded_resource = builder.encode(&resource).unwrap();
    assert_eq!(encoded_resource.kind, kind::server::RESOURCE_NAME);
    assert_eq!(encoded_resource.payload, resource_bytes);
    assert!(builder.is_resource_registered(3));

    let encoded_appearance = builder.encode(&packet).unwrap();
    assert_eq!(encoded_appearance.kind, kind::server::APPEARANCE);
    assert_eq!(encoded_appearance.payload, bytes);
    assert_eq!(
        ServerPacket::decode(encoded_appearance.kind, &encoded_appearance.payload).unwrap(),
        packet
    );
}

#[test]
fn no_icon_sentinel_needs_no_resource_and_raw_bypass_is_rejected() {
    let bytes = appearance("", 0xffff, "");
    let packet = ServerPacket::decode(kind::server::APPEARANCE, &bytes).unwrap();
    let mut builder = OutboundServerBuilder::new();
    assert_eq!(builder.encode(&packet).unwrap().payload, bytes);

    let bypass = ServerPacket::Unknown(RawPacket {
        kind: kind::server::APPEARANCE,
        payload: &bytes,
    });
    assert_eq!(
        builder.encode(&bypass),
        Err(OutboundServerError::ProtectedPacketRequiresTypedVariant {
            kind: kind::server::APPEARANCE,
        })
    );
}

#[test]
fn every_known_server_selector_requires_its_unified_typed_variant() {
    let mut builder = OutboundServerBuilder::new();
    for entry in rustydream_protocol::inventory::OUTER_SELECTOR_INVENTORY_516_1687
        .iter()
        .filter(|entry| {
            entry.direction == rustydream_protocol::inventory::Direction::ServerToClient
                && entry.selector != kind::server::EXTENDED_TRANSPORT
        })
    {
        let bypass = ServerPacket::Unknown(RawPacket {
            kind: entry.selector,
            payload: b"raw",
        });
        assert_eq!(
            builder.encode(&bypass),
            Err(OutboundServerError::ProtectedPacketRequiresTypedVariant {
                kind: entry.selector,
            }),
            "selector {:#06x}",
            entry.selector
        );
    }

    let truly_unknown = ServerPacket::Unknown(RawPacket {
        kind: 0xdead,
        payload: b"raw",
    });
    assert_eq!(builder.encode(&truly_unknown).unwrap().payload, b"raw");
}

#[test]
fn malformed_typed_appearance_cannot_skip_dependency_validation() {
    let bytes = [7, 0, 0, 0, b'x', 0, 1, 1, 1, 1, 1, 1];
    assert!(ServerPacket::decode(kind::server::APPEARANCE, &bytes).is_err());
}
