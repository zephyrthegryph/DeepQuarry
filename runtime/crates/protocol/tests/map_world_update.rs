mod common;

use rustydream_protocol::world::{
    LifecycleReferenceWidth, MapInternalValueCodecContext, MapWorldUpdateState5161687,
    decode_map_world_update_516_1687, encode_map_world_update_516_1687,
};

fn context() -> MapInternalValueCodecContext {
    MapInternalValueCodecContext {
        reference_width: LifecycleReferenceWidth::ExtendedU32,
        maximum_depth: 32,
        maximum_list_count: 8192,
    }
}

#[test]
fn retained_current_world_updates_round_trip_canonically() {
    let bytes = common::hex(
        "6700000200000002000130460000000000000000000000000000420000000000040000000001000000000100000000010000000000000001000000000100ffff0000010000000001000201000000000100050000000100000000010000000000000000000000000000",
    );
    let decoded = decode_map_world_update_516_1687(&bytes, context()).unwrap();
    assert_eq!(
        encode_map_world_update_516_1687(&decoded, context()).unwrap(),
        bytes
    );
}

#[test]
fn state_does_not_commit_a_late_invalid_section() {
    let bytes = common::hex(
        "6700000200000002000130460000000000000000000000000000420000000000040000000001000000000100000000010000000000000001000000000100ffff0000010000000001000201000000000100050000000100000000010000000000000000000000000000",
    );
    let mut decoded = decode_map_world_update_516_1687(&bytes, context()).unwrap();
    let mut state = MapWorldUpdateState5161687::default();
    state.apply(&decoded, context()).unwrap();
    let before = state.clone();
    decoded.sections.section_2[0].context = None;
    assert!(state.apply(&decoded, context()).is_err());
    assert_eq!(state, before);
}
