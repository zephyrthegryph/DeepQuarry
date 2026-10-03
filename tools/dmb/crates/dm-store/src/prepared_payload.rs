//! Private authentication certificates; preparation is not durable admission.
use super::*;
pub(super) struct AuthenticatedPayload{envelope:Vec<u8>,identity:Digest256}
impl AuthenticatedPayload{
    pub(super) fn borrowed(bytes:&[u8])->Self{let envelope=encode_record(bytes);let identity=Digest256::new(envelope[..32].try_into().expect("encoded SHA prefix"));Self{envelope,identity}}
    pub(super) fn owned(mut bytes:Vec<u8>)->Self{
        let identity=Digest256::new(Sha256::digest(&bytes).into());let len=bytes.len();
        bytes.reserve_exact(32);bytes.resize(len+32,0);bytes.copy_within(..len,32);bytes[..32].copy_from_slice(identity.as_bytes());
        Self{envelope:bytes,identity}
    }
    pub(super) fn identity(&self)->Digest256{self.identity}
    pub(super) fn payload(&self)->&[u8]{&self.envelope[32..]}
    pub(super) fn envelope(&self)->&[u8]{&self.envelope}
}
pub(super) struct PreparedChange{pub key:Key,pub payload:AuthenticatedPayload}
#[derive(Clone,Copy)]
pub(super) enum PublicationChange<'a>{Raw(&'a Change),Prepared(&'a Key,&'a AuthenticatedPayload)}
impl PublicationChange<'_>{
    pub(super) fn key(&self)->&Key{match self{Self::Raw(change)=>match change{Change::Put(key,_)|Change::Delete(key)=>key},Self::Prepared(key,_)=>key}}
    pub(super) fn payload(&self)->Option<&[u8]>{match self{Self::Raw(Change::Put(_,bytes))=>Some(bytes),Self::Raw(Change::Delete(_))=>None,Self::Prepared(_,payload)=>Some(payload.payload())}}
    pub(super) fn prepared(&self)->Option<&AuthenticatedPayload>{match self{Self::Prepared(_,payload)=>Some(payload),_=>None}}
}
pub(super) enum EncodedPayload<'a>{Owned(AuthenticatedPayload),Prepared(&'a AuthenticatedPayload)}
impl EncodedPayload<'_>{pub(super) fn token(&self)->&AuthenticatedPayload{match self{Self::Owned(payload)=>payload,Self::Prepared(payload)=>payload}}}
