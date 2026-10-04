//! Bounded transport encoding without an unbounded intermediate byte vector.
use std::io::{self, Write};

/// A byte buffer that rejects an entire write before growing past its limit.
/// This is a transport bound, not a semantic identity or publication receipt.
pub struct BoundedBytes {
    bytes: Vec<u8>,
    limit: usize,
}

impl BoundedBytes {
    pub fn new(limit: usize) -> Self { Self { bytes: Vec::new(), limit } }
    pub fn len(&self) -> usize { self.bytes.len() }
    pub fn is_empty(&self) -> bool { self.bytes.is_empty() }
    pub fn limit(&self) -> usize { self.limit }
    pub fn capacity(&self) -> usize { self.bytes.capacity() }
    pub fn as_slice(&self) -> &[u8] { &self.bytes }
    pub fn into_inner(self) -> Vec<u8> { self.bytes }
}

impl Write for BoundedBytes {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let length = self.bytes.len().checked_add(bytes.len())
            .filter(|length| *length <= self.limit)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "encoded payload exceeds byte limit"))?;
        if length > self.bytes.capacity() {
            // Reserve only the permitted extent. A large encoder write cannot
            // cause an allocation before the limit check above.
            let target = self.bytes.capacity().saturating_mul(2).max(256)
                .max(length).min(self.limit);
            self.bytes.try_reserve_exact(target - self.bytes.len())
                .map_err(io::Error::other)?;
        }
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> { Ok(()) }
}
