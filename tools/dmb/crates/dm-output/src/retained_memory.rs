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
impl AllocationReservation {
 pub fn account(&self)->&std::sync::Arc<AllocationAccount>{&self.account}
 /// Resize one live reservation without temporarily charging both versions.
 pub fn resize(&mut self,bytes:usize){
  if bytes>self.bytes {let delta=bytes-self.bytes;self.account.live.fetch_update(std::sync::atomic::Ordering::AcqRel,std::sync::atomic::Ordering::Acquire,|value|value.checked_add(delta)).expect("allocation accounting overflow");}
  else if bytes<self.bytes {self.account.live.fetch_sub(self.bytes-bytes,std::sync::atomic::Ordering::AcqRel);}
  self.bytes=bytes;
 }
}
impl Drop for AllocationReservation {fn drop(&mut self){self.account.live.fetch_sub(self.bytes,std::sync::atomic::Ordering::AcqRel);}}

/// A bounded mutable producer's inclusive heap footprint. Implementations must
/// neither allocate nor perform IO. Shared aliases may be charged conservatively.
pub trait RetainedSize {
 fn retained_size(&self)->usize;
 /// Hard upper bound during any mutation admitted by this producer. This is a
 /// reservation, not permission to increase the producer's actual cache budget.
 fn mutation_bound(&self)->usize;
}
struct AccountedValue<T>{value:T,reservation:AllocationReservation}
/// Container mutations own a live reservation. Immutable locks and account
/// reads never traverse payloads; actual heap size is measured on dirty unlock.
pub struct AccountedMutex<T:RetainedSize>{inner:std::sync::Mutex<AccountedValue<T>>}
pub struct AccountedGuard<'a,T:RetainedSize>{inner:std::sync::MutexGuard<'a,AccountedValue<T>>,dirty:bool}
impl<T:RetainedSize> AccountedMutex<T>{
 pub fn new(value:T,account:&std::sync::Arc<AllocationAccount>)->Self {
  let reservation=account.reserve(value.retained_size());Self{inner:std::sync::Mutex::new(AccountedValue{value,reservation})}
 }
 pub fn lock(&self)->std::sync::LockResult<AccountedGuard<'_,T>>{
  match self.inner.lock(){
   Ok(inner)=>Ok(AccountedGuard{inner,dirty:false}),
   Err(error)=>Err(std::sync::PoisonError::new(AccountedGuard{inner:error.into_inner(),dirty:false})),
  }
 }
}
impl<T:RetainedSize> std::ops::Deref for AccountedGuard<'_,T>{type Target=T;fn deref(&self)->&T{&self.inner.value}}
impl<T:RetainedSize> std::ops::DerefMut for AccountedGuard<'_,T>{
 fn deref_mut(&mut self)->&mut T{
  if !self.dirty {
   // Reserve BEFORE exposing mutation: concurrent account readers must cover
   // growth even while the producer lock is held or unwinding.
   let bound=self.inner.value.mutation_bound().max(self.inner.reservation.bytes);
   self.inner.reservation.resize(bound);self.dirty=true;
  }
  &mut self.inner.value
 }
}
impl<T:RetainedSize> Drop for AccountedGuard<'_,T>{
 fn drop(&mut self){if self.dirty {let bytes=self.inner.value.retained_size();self.inner.reservation.resize(bytes);}}
}
