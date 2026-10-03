//! Immutable value vectors shared by output certificates and generations.
//! Serialization is exactly the vector's sequence, independent of ownership.
use serde::{Deserialize,Serialize};
use std::{ops::Deref,sync::Arc};
#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(transparent)]
pub struct SharedValues<T>(Arc<Vec<T>>);
impl<T> Default for SharedValues<T>{fn default()->Self{Self(Arc::new(Vec::new()))}}
impl<T> From<Vec<T>> for SharedValues<T>{fn from(values:Vec<T>)->Self{Self(Arc::new(values))}}
impl<T> std::iter::FromIterator<T> for SharedValues<T>{fn from_iter<I:IntoIterator<Item=T>>(iter:I)->Self{iter.into_iter().collect::<Vec<_>>().into()}}
impl<T> Deref for SharedValues<T>{type Target=Vec<T>;fn deref(&self)->&Vec<T>{&self.0}}
impl<T:PartialEq> PartialEq<Vec<T>> for SharedValues<T>{fn eq(&self,other:&Vec<T>)->bool{self.as_slice()==other.as_slice()}}
impl<T:PartialEq> PartialEq<SharedValues<T>> for Vec<T>{fn eq(&self,other:&SharedValues<T>)->bool{self.as_slice()==other.as_slice()}}
impl<'a,T> IntoIterator for &'a SharedValues<T>{type Item=&'a T;type IntoIter=std::slice::Iter<'a,T>;fn into_iter(self)->Self::IntoIter{self.iter()}}
impl<T> SharedValues<T>{
 pub fn charge_retained(&self,ledger:&mut crate::retained_memory::RetainedMemoryLedger,heap:impl Fn(&T)->usize){
  ledger.add_shared(Arc::as_ptr(&self.0),32+std::mem::size_of::<Vec<T>>()+self.capacity()*std::mem::size_of::<T>()+self.iter().map(heap).sum::<usize>());
 }
}
