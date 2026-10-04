//! Exact ordered descriptor projection shared by its producer and recorder.
use sha2::{Digest,Sha256};
pub(crate) use crate::bootstrap::DescriptorSpanIdentity;
pub(crate) fn canonical_digest(value:&str)->Option<[u8;32]>{
 if value.len()!=64{return None;}let mut bytes=[0;32];
 for(at,pair)in value.as_bytes().chunks_exact(2).enumerate(){let digit=|byte:u8|match byte{b'0'..=b'9'=>Some(byte-b'0'),b'a'..=b'f'=>Some(byte-b'a'+10),_=>None};bytes[at]=digit(pair[0])?*16+digit(pair[1])?;}Some(bytes)
}
pub(crate) fn digest_bytes(rows:impl IntoIterator<Item=Option<([u8;32],[u8;32])>>)->Option<(usize,[u8;32])>{
 let mut hash=Sha256::new();hash.update(b"dm-descriptor-span-v1");let mut count=0usize;
 for row in rows{if count==1024{return None;}let(body,frame)=row?;hash.update(body);hash.update(frame);count+=1;}
 if count==0{return None;}hash.update((count as u64).to_le_bytes());Some((count,hash.finalize().into()))
}
pub(crate) fn digest<'a>(rows:impl IntoIterator<Item=(&'a str,&'a str)>)->Option<(usize,[u8;32])>{digest_bytes(rows.into_iter().map(|(body,frame)|Some((canonical_digest(body)?,canonical_digest(frame)?))))}
