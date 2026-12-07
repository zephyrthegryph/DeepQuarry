//! The DreamDaemon scene captures of network lane 2 (`captures/headless-net-scene-516.1687`) through the crate's decoders:
//! every `0x0008` lifecycle packet and every `0x0007` world update must walk, so the map encoder can build on the same types.

use rustydream_protocol::world::{
    LifecycleMixedCodecContext, LifecycleReferenceWidth, MapInternalValueCodecContext, decode_lifecycle_mixed_packet,
    decode_map_world_update_516_1687,
};

fn frames(name: &str) -> Vec<(u16, Vec<u8>)> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../captures/headless-net-scene-516.1687").join(name);
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter(|l| l.starts_with("type="))
        .map(|l| {
            let kind = u16::from_str_radix(&l[7..11], 16).unwrap();
            let hex = l.split("hex=").nth(1).unwrap_or("").trim();
            (kind, (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect())
        })
        .collect()
}

#[test]
fn scene_map_packets_walk() {
    let value = MapInternalValueCodecContext { reference_width: LifecycleReferenceWidth::ExtendedU32, maximum_depth: 32, maximum_list_count: 65535 };
    let mut failures = Vec::new();
    for name in ["scene1.headless.txt", "scene2.headless.txt"] {
        for (i, (kind, payload)) in frames(name).into_iter().enumerate() {
            let result = match kind {
                0x0008 => decode_lifecycle_mixed_packet(&payload, LifecycleMixedCodecContext::PINNED_516_1687).map(|_| ()),
                0x0007 => decode_map_world_update_516_1687(&payload, value).map(|_| ()),
                _ => continue,
            };
            if let Err(e) = result {
                failures.push(format!("{name} #{i} {kind:#06x} len {}: {e:?} {}", payload.len(), payload.iter().map(|b| format!("{b:02x}")).collect::<String>()));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
