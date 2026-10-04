//! Shared byte payloads with copy-on-write mutation and unchanged serialization.
use serde::{Serialize,Deserialize};
use std::{borrow::Borrow,ops::{Deref,DerefMut},sync::{Arc,OnceLock}};
#[derive(Clone,Debug,Default)]
pub struct SharedBytes(Arc<Vec<u8>>,Arc<OnceLock<[u8;32]>>);
impl Serialize for SharedBytes{fn serialize<S:serde::Serializer>(&self,serializer:S)->Result<S::Ok,S::Error>{self.0.serialize(serializer)}}
impl<'de> Deserialize<'de> for SharedBytes{fn deserialize<D:serde::Deserializer<'de>>(deserializer:D)->Result<Self,D::Error>{Ok(Vec::<u8>::deserialize(deserializer)?.into())}}
impl Eq for SharedBytes{}
impl std::hash::Hash for SharedBytes{fn hash<H:std::hash::Hasher>(&self,state:&mut H){std::hash::Hash::hash(&self.0,state)}}
impl From<Vec<u8>> for SharedBytes{fn from(bytes:Vec<u8>)->Self{Self(Arc::new(bytes),Arc::new(OnceLock::new()))}}
impl From<&[u8]> for SharedBytes{fn from(bytes:&[u8])->Self{bytes.to_vec().into()}}
impl Deref for SharedBytes{type Target=Vec<u8>;fn deref(&self)->&Vec<u8>{&self.0}}
impl DerefMut for SharedBytes{fn deref_mut(&mut self)->&mut Vec<u8>{{self.1=Arc::new(OnceLock::new());Arc::make_mut(&mut self.0)}}}
impl Borrow<[u8]> for SharedBytes{fn borrow(&self)->&[u8]{self.as_slice()}}
impl AsRef<[u8]> for SharedBytes{fn as_ref(&self)->&[u8]{self.as_slice()}}
impl PartialEq for SharedBytes{fn eq(&self,other:&Self)->bool{Arc::ptr_eq(&self.0,&other.0)||self.as_slice()==other.as_slice()}}
impl PartialEq<Vec<u8>> for SharedBytes{fn eq(&self,other:&Vec<u8>)->bool{self.as_slice()==other.as_slice()}}
impl PartialEq<[u8]> for SharedBytes{fn eq(&self,other:&[u8])->bool{self.as_slice()==other}}
impl PartialEq<&[u8]> for SharedBytes{fn eq(&self,other:&&[u8])->bool{self.as_slice()==*other}}
impl<const N:usize> PartialEq<&[u8;N]> for SharedBytes{fn eq(&self,other:&&[u8;N])->bool{self.as_slice()==other.as_slice()}}
impl<const N:usize> PartialEq<[u8;N]> for SharedBytes{fn eq(&self,other:&[u8;N])->bool{self.as_slice()==other.as_slice()}}
impl PartialEq<SharedBytes> for Vec<u8>{fn eq(&self,other:&SharedBytes)->bool{self.as_slice()==other.as_slice()}}
impl SharedBytes{
 /// Content identity belongs to this immutable COW value, never its address.
 /// Mutable access revokes this shared receipt before returning writable bytes.
 pub fn content_digest(&self)->[u8;32]{use sha2::{Digest,Sha256};*self.1.get_or_init(||Sha256::digest(self.as_slice()).into())}
 /// Runtime allocation identity for accounting only, never serialized validity.
 pub fn allocation(&self)->(*const Vec<u8>,usize){(Arc::as_ptr(&self.0),self.0.capacity()+std::mem::size_of::<Vec<u8>>()+std::mem::size_of::<OnceLock<[u8;32]>>()+64)}
}

impl Ord for SharedBytes{fn cmp(&self,other:&Self)->std::cmp::Ordering{if Arc::ptr_eq(&self.0,&other.0){std::cmp::Ordering::Equal}else{self.as_slice().cmp(other.as_slice())}}}
impl PartialOrd for SharedBytes{fn partial_cmp(&self,other:&Self)->Option<std::cmp::Ordering>{Some(self.cmp(other))}}
