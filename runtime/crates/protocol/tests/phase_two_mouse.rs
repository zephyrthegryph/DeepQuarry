//! Phase two's mouse word and the 45-byte form, against DreamDaemon 516.1687 (one probe world per overridden mouse proc,
//! `runtime/docs/net-threads.md` "Mouse and links"; the hex is each world's 0x003b as the synthetic client received it).

use rustydream_protocol::initialization::{
    ServerPhaseTwo5161687 as P, decode_server_phase_two_516_1687, decode_server_phase_two_extension_516_1687,
    encode_server_phase_two_with_extension_516_1687,
};

/// (world, 0x003b payload, mouse word without the extension bit, extension word)
const SAMPLES: &[(&str, &str, u16, Option<u32>)] = &[
    ("client MouseEntered", "000001000001000000000000408300020402ea01000000436f6d6d616e647300ff9706000004020000", P::MOUSE_HOVER, None),
    ("client MouseMove", "00000100000100000000000040830082010000000402ea01000000436f6d6d616e647300ff9706000004020000", P::MOUSE_HOVER, Some(P::EXTENSION_MOUSE_MOVE)),
    ("client MouseWheel", "00000100000100000000000040830080020000000402ea01000000436f6d6d616e647300ff9706000004020000", 0, Some(P::EXTENSION_MOUSE_WHEEL)),
    ("client DblClick", "000101000001000000000000488300000402ea01000000436f6d6d616e647300ff9706000004020000", 0, None),
    ("atom MouseDrag + MouseDrop", "000001000001000000000000408380010402ea01000000436f6d6d616e647300ff9706000004020000", P::MOUSE_DRAG | P::MOUSE_DROP, None),
];

#[test]
fn phase_two_mouse_forms_round_trip() {
    for (name, hex, word, extension) in SAMPLES {
        let bytes = hex::decode(hex).unwrap();
        let phase = decode_server_phase_two_516_1687(&bytes).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!(phase.mouse_procs() & !P::MOUSE_EXTENSION, *word, "{name}: mouse word");
        assert_eq!(decode_server_phase_two_extension_516_1687(&bytes), *extension, "{name}: extension");
        assert_eq!(bytes.len(), if extension.is_some() { 45 } else { 41 }, "{name}");
        let mut again = phase;
        again.set_mouse_procs(phase.mouse_procs() & !P::MOUSE_EXTENSION);
        assert_eq!(encode_server_phase_two_with_extension_516_1687(again, *extension), bytes, "{name}: re-encoded");
    }
    // DblClick: byte 1 and feature bit 0x0008.
    let dbl = hex::decode(SAMPLES.iter().find(|s| s.0 == "client DblClick").unwrap().1).unwrap();
    assert_eq!(dbl[1], 1);
    assert_ne!(u16::from_le_bytes([dbl[12], dbl[13]]) & P::FEATURE_CUSTOM_DBLCLICK_PROC, 0);
}
