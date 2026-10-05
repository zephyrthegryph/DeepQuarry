//! Portable fixed-width SHA-256 identities for immutable cache records.
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Exactly 32 digest bytes. Binary codecs use a byte value; human-readable codecs use
/// exact byte sequences without allocating a sequence-sized buffer.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct Digest256([u8; 32]);
impl Digest256 {
    pub const fn new(bytes: [u8; 32]) -> Self { Self(bytes) }
    pub const fn as_bytes(&self) -> &[u8; 32] { &self.0 }
    pub const fn into_bytes(self) -> [u8; 32] { self.0 }
}
impl From<[u8; 32]> for Digest256 {
    fn from(bytes: [u8; 32]) -> Self { Self::new(bytes) }
}
impl Serialize for Digest256 {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_bytes(&self.0)
    }
}
impl<'de> Deserialize<'de> for Digest256 {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = Digest256;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("exactly 32 digest bytes")
            }
            fn visit_bytes<E: serde::de::Error>(self, bytes: &[u8]) -> Result<Self::Value, E> {
                let bytes = bytes.try_into().map_err(|_| E::custom("digest must contain exactly 32 bytes"))?;
                Ok(Digest256(bytes))
            }
            fn visit_byte_buf<E: serde::de::Error>(self, bytes: Vec<u8>) -> Result<Self::Value, E> {
                self.visit_bytes(&bytes)
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                if seq.size_hint().is_some_and(|len| len != 32) {
                    return Err(serde::de::Error::custom("digest must contain exactly 32 bytes"));
                }
                let mut bytes = [0u8; 32];
                for byte in &mut bytes {
                    *byte = seq.next_element()?.ok_or_else(|| <A::Error as serde::de::Error>::custom("short digest"))?;
                }
                if seq.next_element::<u8>()?.is_some() {
                    return Err(serde::de::Error::custom("long digest"));
                }
                Ok(Digest256(bytes))
            }
        }
        deserializer.deserialize_bytes(Visitor)
    }
}
