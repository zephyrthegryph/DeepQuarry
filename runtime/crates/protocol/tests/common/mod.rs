#![allow(dead_code)]

pub fn hex(input: &str) -> Vec<u8> {
    let compact: Vec<_> = input
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    assert_eq!(
        compact.len() % 2,
        0,
        "hex fixture must contain complete bytes"
    );
    compact
        .chunks_exact(2)
        .map(|pair| {
            fn digit(byte: u8) -> u8 {
                match byte {
                    b'0'..=b'9' => byte - b'0',
                    b'a'..=b'f' => byte - b'a' + 10,
                    b'A'..=b'F' => byte - b'A' + 10,
                    _ => panic!("invalid hex fixture"),
                }
            }
            digit(pair[0]) << 4 | digit(pair[1])
        })
        .collect()
}

pub fn every_truncation(bytes: &[u8], mut assertion: impl FnMut(&[u8])) {
    for length in 0..bytes.len() {
        assertion(&bytes[..length]);
    }
}

/// Exercise a canonical exact decoder/encoder against the common framing
/// failure modes. Use only for grammars where no strict prefix is itself a
/// second valid form.
pub fn assert_strict_roundtrip(
    fixture: &[u8],
    mut decode_and_reencode: impl FnMut(&[u8]) -> Result<Vec<u8>, String>,
) {
    assert_eq!(
        decode_and_reencode(fixture).unwrap(),
        fixture,
        "canonical re-encoding changed bytes"
    );
    every_truncation(fixture, |truncated| {
        assert!(
            decode_and_reencode(truncated).is_err(),
            "accepted truncation at {} of {} bytes",
            truncated.len(),
            fixture.len()
        );
    });
    for trailer in [0, 0x7f, 0xff] {
        let mut overlong = fixture.to_vec();
        overlong.push(trailer);
        assert!(
            decode_and_reencode(&overlong).is_err(),
            "accepted trailing byte {trailer:#04x}"
        );
    }
}
