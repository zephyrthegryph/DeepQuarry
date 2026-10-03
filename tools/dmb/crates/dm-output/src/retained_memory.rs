//! Live phase-boundary accounting for shared immutable allocations and stores.
use std::collections::HashMap;
#[derive(Default)]
pub struct RetainedMemoryLedger {owned:usize,shared:HashMap<(&'static str,usize),usize>,bytes:usize}
impl RetainedMemoryLedger {
 pub fn new()->Self {Self::default()}
 pub fn add_owned(&mut self,bytes:usize) {self.owned=self.owned.saturating_add(bytes);self.bytes=self.bytes.saturating_add(bytes);}
 /// Allocation type and address identify ownership; content equality is irrelevant.
 /// Repeated observations use the largest live charge, including mutable stores.
 pub fn add_shared<T:?Sized>(&mut self,ptr:*const T,bytes:usize) {
  let key=(std::any::type_name::<T>(),ptr as *const () as usize);
  let prior=self.shared.entry(key).or_insert(0);if bytes>*prior {self.bytes=self.bytes.saturating_add(bytes-*prior);*prior=bytes;}
 }
 pub fn bytes(&self)->usize {self.bytes}
}
