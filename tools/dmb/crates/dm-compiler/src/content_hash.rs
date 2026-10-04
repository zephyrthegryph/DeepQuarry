//! Stream canonical MessagePack into a digest without an intermediate byte tree.
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::{self, Write};

struct HashSink(Sha256);
impl Write for HashSink {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.update(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> { Ok(()) }
}

/// Same bytes as `rmp_serde::to_vec`, including the caller's domain prefix.
pub(crate) fn compact<T: Serialize + ?Sized>(domain: &[u8], value: &T) -> Option<[u8; 32]> {
    let mut sink = HashSink(Sha256::new());
    sink.0.update(domain);
    value.serialize(&mut rmp_serde::Serializer::new(&mut sink)).ok()?;
    Some(sink.0.finalize().into())
}

/// Same bytes as `rmp_serde::to_vec_named`; callers retain their existing schema.
pub(crate) fn named<T: Serialize + ?Sized>(domain: &[u8], value: &T) -> Option<[u8; 32]> {
    let mut sink = HashSink(Sha256::new());
    sink.0.update(domain);
    value.serialize(&mut rmp_serde::Serializer::new(&mut sink).with_struct_map()).ok()?;
    Some(sink.0.finalize().into())
}

pub(crate) fn text(digest: [u8; 32]) -> String {
    use std::fmt::Write;
    let mut output = String::with_capacity(64);
    for byte in digest { let _ = write!(output, "{byte:02x}"); }
    output
}

/// Canonical digest plus exact encoded byte count, without retaining a buffer.
/// Used for attributing large component proofs; ordinary hashes stay uncounted.
pub(crate) fn compact_with_bytes<T:Serialize+?Sized>(domain:&[u8],value:&T)->Option<([u8;32],usize)> {
    struct Counted {hash:Sha256,bytes:usize}
    impl Write for Counted {
        fn write(&mut self,bytes:&[u8])->io::Result<usize>{self.hash.update(bytes);self.bytes=self.bytes.saturating_add(bytes.len());Ok(bytes.len())}
        fn flush(&mut self)->io::Result<()>{Ok(())}
    }
    let mut sink=Counted {hash:Sha256::new(),bytes:0};sink.write_all(domain).ok()?;
    value.serialize(&mut rmp_serde::Serializer::new(&mut sink)).ok()?;
    Some((sink.hash.finalize().into(),sink.bytes))
}

/// Shared deterministic transport/query partition boundary. Identities are
/// content roots; source positions and occurrence ordinals never choose cuts.
/// Callers retain their exact semantic encoding and separate provenance gates.
pub(crate) fn ordered_anchor_boundary(count:usize,min:usize,max:usize,identity:&[u8;32])->bool {
    ordered_anchor_boundary_target(count,min,256,max,identity)
}

/// The target is an explicit power of two in the producer's partition contract.
pub(crate) fn ordered_anchor_boundary_target(count:usize,min:usize,target:usize,max:usize,identity:&[u8;32])->bool {
    assert!(target.is_power_of_two(),"content anchor target must be a power of two");
    count>=max||(count>=min&&u64::from_le_bytes(identity[..8].try_into().expect("fixed content root"))&(target as u64-1)==0)
}
