use rustydream_protocol::{
    packet::{ServerPacket, kind},
    resources::ResourceCacheAdvertisement,
};

fn appearance(payload: &[u8]) -> rustydream_protocol::packet::AppearanceDescription<'_> {
    match ServerPacket::decode(kind::server::APPEARANCE, payload).unwrap() {
        ServerPacket::Appearance(value) => value,
        _ => unreachable!(),
    }
}

#[test]
fn distinct_dmi_compiler_ids_and_registrations_reverse_together() {
    let id_a = ResourceCacheAdvertisement {
        resource_id: 0x2c0e_32dc,
        resource_type: 3,
    };
    let id_b = ResourceCacheAdvertisement {
        resource_id: 0x049b_07ed,
        resource_type: 3,
    };
    assert_eq!(
        ServerPacket::decode(
            kind::server::CACHE_LIST,
            &hex::decode("dc320e2c03ed079b0403").unwrap()
        )
        .unwrap(),
        ServerPacket::CacheList(vec![id_a, id_b])
    );
    assert_eq!(
        ServerPacket::decode(
            kind::server::CACHE_LIST,
            &hex::decode("ed079b0403dc320e2c03").unwrap()
        )
        .unwrap(),
        ServerPacket::CacheList(vec![id_b, id_a])
    );

    for (payload, index, filename) in [
        (b"\0\0\0\0distinct-a.dmi\0".as_slice(), 0, "distinct-a.dmi"),
        (
            b"\x01\0\0\0distinct-b.dmi\0".as_slice(),
            1,
            "distinct-b.dmi",
        ),
        (b"\0\0\0\0distinct-b.dmi\0".as_slice(), 0, "distinct-b.dmi"),
        (
            b"\x01\0\0\0distinct-a.dmi\0".as_slice(),
            1,
            "distinct-a.dmi",
        ),
    ] {
        assert!(matches!(
            ServerPacket::decode(kind::server::RESOURCE_NAME, payload).unwrap(),
            ServerPacket::ResourceName(value)
                if value.registration_index == index && value.filename == filename
        ));
    }
}

#[test]
fn appearance_icon_indexes_follow_the_reversed_resource_table() {
    let ab_a_bytes = hex::decode("00000000610000000000000061000020002000000000000204000000000001ffff0000000000000000000000400000").unwrap();
    let ab_b_bytes = hex::decode("04000000620000010000000062000020002000000000000204000000000001ffff0000000000000000000040400000").unwrap();
    let ab_a = appearance(&ab_a_bytes);
    let ab_b = appearance(&ab_b_bytes);
    assert_eq!((ab_a.name, ab_a.icon_resource_index), ("a", 0));
    assert_eq!((ab_b.name, ab_b.icon_resource_index), ("b", 1));

    let ba_b_bytes = hex::decode("00000000620000000000000062000020002000000000000204000000000001ffff0000000000000000000000400000").unwrap();
    let ba_a_bytes = hex::decode("04000000610000010000000061000020002000000000000204000000000001ffff0000000000000000000040400000").unwrap();
    let ba_b = appearance(&ba_b_bytes);
    let ba_a = appearance(&ba_a_bytes);
    assert_eq!((ba_b.name, ba_b.icon_resource_index), ("b", 0));
    assert_eq!((ba_a.name, ba_a.icon_resource_index), ("a", 1));
}
