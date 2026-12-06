use rustydream_protocol::packet::ServerPacket;
use serde_json::Value;

#[test]
fn retained_headless_client_image_add_remove_frames_replay_losslessly() {
    let path = format!(
        "{}/../../captures/headless-client-images-516.1687/capture.headless.json.txt",
        env!("CARGO_MANIFEST_DIR")
    );
    let capture: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let frames = capture["frames"].as_array().unwrap();
    assert_eq!(frames.len(), 4);
    for frame in frames {
        let selector = match frame["selector"].as_str().unwrap() {
            "0x0033" => 0x0033,
            "0x0034" => 0x0034,
            other => panic!("unexpected selector {other}"),
        };
        let payload = hex::decode(frame["payload_hex"].as_str().unwrap()).unwrap();
        let packet = ServerPacket::decode(selector, &payload).unwrap();
        assert_eq!(packet.kind(), selector);
        assert_eq!(packet.encode_payload().unwrap(), payload);
    }
}
