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

/// Live ownership of an arena's allocations. Reservations follow allocation
/// lifetimes, independently of which immutable root currently reaches them.
#[derive(Default)]
pub struct AllocationAccount {live:std::sync::atomic::AtomicUsize}
impl AllocationAccount {
 pub fn reserve(self:&std::sync::Arc<Self>,bytes:usize)->AllocationReservation{
  self.live.fetch_update(std::sync::atomic::Ordering::AcqRel,std::sync::atomic::Ordering::Acquire,|value|value.checked_add(bytes)).expect("allocation accounting overflow");
  AllocationReservation{account:self.clone(),bytes}
 }
 pub fn live_bytes(&self)->usize {self.live.load(std::sync::atomic::Ordering::Acquire)}
 pub fn charge(self:&std::sync::Arc<Self>,ledger:&mut RetainedMemoryLedger){ledger.add_shared(std::sync::Arc::as_ptr(self),self.live.load(std::sync::atomic::Ordering::Acquire).saturating_add(std::mem::size_of::<Self>()+32));}
}
pub struct AllocationReservation {account:std::sync::Arc<AllocationAccount>,bytes:usize}
impl AllocationReservation {pub fn account(&self)->&std::sync::Arc<AllocationAccount>{&self.account}}
impl Drop for AllocationReservation {fn drop(&mut self){self.account.live.fetch_sub(self.bytes,std::sync::atomic::Ordering::AcqRel);}}
