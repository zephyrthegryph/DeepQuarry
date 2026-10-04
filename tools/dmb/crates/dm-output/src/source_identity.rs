//! Streaming producer representation proofs, never native output byte receipts.
use std::io;
use serde::Serialize;
use sha2::{Digest,Sha256};
pub(crate) struct SourceHash(Sha256);
impl io::Write for SourceHash{fn write(&mut self,bytes:&[u8])->io::Result<usize>{self.0.update(bytes);Ok(bytes.len())}fn flush(&mut self)->io::Result<()>{Ok(())}}
impl SourceHash{
 pub(crate) fn new(domain:&[u8])->Self{let mut hash=Sha256::new();hash.update(domain);Self(hash)}
 pub(crate) fn part<T:Serialize+?Sized>(&mut self,value:&T)->io::Result<()>{value.serialize(&mut rmp_serde::Serializer::new(self)).map_err(io::Error::other)}
 pub(crate) fn finish(self)->[u8;32]{self.0.finalize().into()}
}
