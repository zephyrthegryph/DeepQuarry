//! BYOND string/resource checksums and native hub password encoding.
use std::sync::OnceLock;

pub fn nqcrc(mut state: u32, bytes: &[u8]) -> u32 {
    static TABLE: OnceLock<[[u32; 256]; 4]> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut values = [0; 256];
        for (index, entry) in values.iter_mut().enumerate() {
            let mut value = (index as u32) << 24;
            for _ in 0..8 {
                value = (value << 1) ^ if value & 0x8000_0000 != 0 { 0xaf } else { 0 };
            }
            *entry = value;
        }
        let mut slices = [[0; 256]; 4];
        slices[0] = values;
        for slice in 1..4 {
            for byte in 0..256 {
                let previous = slices[slice - 1][byte];
                slices[slice][byte] = (previous << 8) ^ values[(previous >> 24) as usize];
            }
        }
        slices
    });
    // Four zero-byte transitions distribute over XOR. This is the same
    // big-endian polynomial recurrence, with four independent lookups rather
    // than a dependency on the previous state for every input byte.
    let mut chunks = bytes.chunks_exact(4);
    for chunk in &mut chunks {
        let word = state ^ u32::from_be_bytes(chunk.try_into().unwrap());
        state = table[3][(word >> 24) as usize]
            ^ table[2][((word >> 16) & 255) as usize]
            ^ table[1][((word >> 8) & 255) as usize]
            ^ table[0][(word & 255) as usize];
    }
    for &byte in chunks.remainder() {
        state = (state << 8) ^ table[0][((state >> 24) as u8 ^ byte) as usize];
    }
    state
}

/// Dream Maker's text-valued world.hub_password transformation.
/// Native 516 uses UTF-8 bytes and lowercase hexadecimal MD5 text in both stages.
pub fn hub_password_hash(password: &[u8]) -> String {
    let inner = format!("{:x}", md5::compute(password));
    let mut outer = Vec::with_capacity(3 + password.len() + inner.len());
    outer.extend_from_slice(b"hub");
    outer.extend_from_slice(password);
    outer.extend_from_slice(inner.as_bytes());
    format!("X{:x}", md5::compute(&outer))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resource_id_example() {
        assert_eq!(nqcrc(u32::MAX, b""), u32::MAX);
        assert_eq!(nqcrc(u32::MAX, b"abc"), 0xa4b0_41b4);
    }
}
