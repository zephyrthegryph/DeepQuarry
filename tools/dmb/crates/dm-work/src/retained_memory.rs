//! Live phase-boundary accounting for shared immutable allocations and stores.
use std::collections::{HashMap,BTreeMap};
use std::sync::Arc;
type AllocationKey=(&'static str,usize);
#[derive(Default)]
pub struct RetainedMemoryLedger {owned:usize,shared:HashMap<AllocationKey,usize>,accounts:HashMap<usize,Arc<AllocationAccount>>,bytes:usize}
impl RetainedMemoryLedger {
 pub fn new()->Self {Self::default()}
 pub fn add_owned(&mut self,bytes:usize) {self.owned=self.owned.saturating_add(bytes);self.bytes=self.bytes.saturating_add(bytes);}
 /// Allocation type and address identify ownership; content equality is irrelevant.
 /// Repeated observations use the largest live charge, including mutable stores.
 pub fn add_shared<T:?Sized>(&mut self,ptr:*const T,bytes:usize) {
  let key=(std::any::type_name::<T>(),ptr as *const () as usize);
  let prior=self.shared.entry(key).or_insert(0);if bytes>*prior {self.bytes=self.bytes.saturating_add(bytes-*prior);*prior=bytes;}
 }
 pub fn add_account(&mut self,account:Arc<AllocationAccount>){self.accounts.entry(Arc::as_ptr(&account) as usize).or_insert(account);}
 /// Compose a producer's frozen ownership frontier without traversing payloads.
 /// Its owner must retain registered allocations; live accounts remain live and
 /// shared allocations deduplicate by their original typed allocation keys.
 pub fn add_registration(&mut self,registration:&RetainedRegistration){
  self.add_owned(registration.owned);
  for &(key,charge) in &registration.shared{
   let prior=self.shared.entry(key).or_insert(0);
   if charge>*prior{self.bytes=self.bytes.saturating_add(charge-*prior);*prior=charge;}
  }
  for account in &registration.accounts{self.add_account(Arc::clone(account));}
 }
 pub fn bytes(&self)->usize {self.bytes.saturating_add(self.accounts.values().map(account_bytes).sum::<usize>())}
 /// Freeze immutable ownership registrations, retaining mutable arenas as live
 /// accounts. Allocation addresses are runtime ownership only, not identities.
 pub fn into_registration(self)->RetainedRegistration{RetainedRegistration{owned:self.owned,shared:self.shared.into_iter().collect(),accounts:self.accounts.into_values().collect()}}
}
fn account_bytes(account:&Arc<AllocationAccount>)->usize{account.live_bytes().saturating_add(std::mem::size_of::<AllocationAccount>()+32)}
/// The owning consumer must keep all registered immutable allocations alive
/// until removing this registration. Mutable data must use live accounts.
pub struct RetainedRegistration {owned:usize,shared:Vec<(AllocationKey,usize)>,accounts:Vec<Arc<AllocationAccount>>}
impl RetainedRegistration {
 pub fn metadata_bytes(&self)->usize{std::mem::size_of::<Self>()+self.shared.capacity()*std::mem::size_of::<(AllocationKey,usize)>()+self.accounts.capacity()*std::mem::size_of::<Arc<AllocationAccount>>()}
}
/// Reference counts compose immutable registrations without rescanning their
/// payloads. Live account totals are read at each budget query.
#[derive(Default)]
pub struct RetainedRegistry {owned:usize,shared:HashMap<AllocationKey,BTreeMap<usize,usize>>,accounts:HashMap<usize,(Arc<AllocationAccount>,usize)>,bytes:usize,bucket_metadata:usize}
impl RetainedRegistry {
 pub fn add(&mut self,registration:&RetainedRegistration){
  self.owned=self.owned.checked_add(registration.owned).expect("retained ownership overflow");self.bytes=self.bytes.checked_add(registration.owned).expect("retained ownership overflow");
  for &(key,charge) in &registration.shared{
   let bucket=self.shared.entry(key).or_default();let metadata=if bucket.is_empty(){0}else{256+bucket.len()*64};let old=bucket.last_key_value().map_or(0,|(charge,_)|*charge);*bucket.entry(charge).or_default()+=1;
   self.bucket_metadata+=256+bucket.len()*64-metadata;
   let new=bucket.last_key_value().map_or(0,|(charge,_)|*charge);self.bytes=self.bytes.checked_add(new-old).expect("retained ownership overflow");
  }
  for account in &registration.accounts{let entry=self.accounts.entry(Arc::as_ptr(account) as usize).or_insert_with(||(account.clone(),0));entry.1+=1;}
 }
 pub fn remove(&mut self,registration:&RetainedRegistration){
  self.owned=self.owned.checked_sub(registration.owned).expect("unregistered retained ownership");self.bytes=self.bytes.checked_sub(registration.owned).expect("unregistered retained ownership");
  for &(key,charge) in &registration.shared{
   let bucket=self.shared.get_mut(&key).expect("unregistered retained allocation");let metadata=256+bucket.len()*64;let old=*bucket.last_key_value().unwrap().0;
   let count=bucket.get_mut(&charge).expect("unregistered retained charge");*count-=1;if *count==0{bucket.remove(&charge);}
   let new=bucket.last_key_value().map_or(0,|(charge,_)|*charge);self.bytes-=old-new;self.bucket_metadata-=metadata-if bucket.is_empty(){0}else{256+bucket.len()*64};if bucket.is_empty(){self.shared.remove(&key);}
  }
  for account in &registration.accounts{let key=Arc::as_ptr(account) as usize;let entry=self.accounts.get_mut(&key).expect("unregistered live account");entry.1-=1;if entry.1==0{self.accounts.remove(&key);}}
 }
 pub fn bytes(&self)->usize{self.bytes_excluding(None)}
 pub fn bytes_excluding(&self,excluded:Option<&Arc<AllocationAccount>>)->usize{
  let excluded=excluded.map(|account|Arc::as_ptr(account) as usize);
  self.bytes.saturating_add(self.accounts.iter().filter(|(key,_)|Some(**key)!=excluded).map(|(_, (account,_))|account_bytes(account)).sum::<usize>())
 }
 pub fn metadata_bytes(&self)->usize{
  std::mem::size_of::<Self>()+self.shared.capacity()*(std::mem::size_of::<(AllocationKey,BTreeMap<usize,usize>)>()+16)
   +self.bucket_metadata
   +self.accounts.capacity()*(std::mem::size_of::<(usize,(Arc<AllocationAccount>,usize))>()+16)
 }
}

/// Live ownership of an arena's allocations. Reservations follow allocation
/// lifetimes, independently of which immutable root currently reaches them.
/// Aggregate tracked allocation admission. This does not measure untracked heaps.
pub struct AdmissionBudget {live:std::sync::atomic::AtomicUsize,limit:usize,denied:std::sync::atomic::AtomicBool}
impl AdmissionBudget {
 pub fn new(limit:usize)->Self{Self{live:Default::default(),limit,denied:Default::default()}}
 pub fn process()->Arc<Self>{
  static PROCESS:std::sync::OnceLock<Arc<AdmissionBudget>>=std::sync::OnceLock::new();
  PROCESS.get_or_init(||{let mb=match std::env::var("DM_RETAINED_MEMORY_MB"){Ok(value)=>match value.parse::<usize>(){Ok(mb)=>mb,Err(_)=>{eprintln!("DM_MEMORY invalid DM_RETAINED_MEMORY_MB={value:?}; using 1024 MiB tracked admission limit");1024}},Err(_)=>1024};Arc::new(Self::new(if mb==0{usize::MAX}else{mb.saturating_mul(1024*1024)}))}).clone()
 }
 pub fn live_bytes(&self)->usize{self.live.load(std::sync::atomic::Ordering::Acquire)}
 pub fn limit(&self)->usize{self.limit}
 pub fn under_pressure(&self)->bool{self.limit!=usize::MAX&&self.live_bytes()>=self.limit}
 /// Consume admission pressure at an existing optional-cache trim boundary.
 pub fn take_pressure(&self)->bool{self.denied.swap(false,std::sync::atomic::Ordering::AcqRel)||self.under_pressure()}
 fn try_charge(&self,bytes:usize)->bool{let accepted=self.live.fetch_update(std::sync::atomic::Ordering::AcqRel,std::sync::atomic::Ordering::Acquire,|value|value.checked_add(bytes).filter(|total|*total<=self.limit)).is_ok();if !accepted{self.denied.store(true,std::sync::atomic::Ordering::Release);}accepted}
 fn charge(&self,bytes:usize){self.live.fetch_update(std::sync::atomic::Ordering::AcqRel,std::sync::atomic::Ordering::Acquire,|value|value.checked_add(bytes)).expect("allocation accounting overflow");}
 fn release(&self,bytes:usize){self.live.fetch_sub(bytes,std::sync::atomic::Ordering::AcqRel);}
}
pub struct AllocationAccount {live:std::sync::atomic::AtomicUsize,budget:Arc<AdmissionBudget>}
impl Default for AllocationAccount {fn default()->Self{Self::with_budget(AdmissionBudget::process())}}
impl AllocationAccount {
 pub fn with_budget(budget:Arc<AdmissionBudget>)->Self{Self{live:Default::default(),budget}}
 pub fn admission_budget(&self)->&Arc<AdmissionBudget>{&self.budget}
 /// Atomically admit a complete allocation frontier under this account's bound.
 /// The returned lease must cover the peak, including temporary conversion
 /// buffers; shrink it only after those buffers have been released. No caller
 /// lock needs to remain held while the admitted producer performs disk I/O.
 pub fn try_reserve(self:&std::sync::Arc<Self>,bytes:usize,limit:usize)->Option<AllocationReservation>{
  if !self.budget.try_charge(bytes){return None;}
  if self.live.fetch_update(std::sync::atomic::Ordering::AcqRel,std::sync::atomic::Ordering::Acquire,|value|value.checked_add(bytes).filter(|total|*total<=limit)).is_err(){self.budget.release(bytes);return None;}
  Some(AllocationReservation{account:self.clone(),bytes})
 }
 pub fn reserve(self:&std::sync::Arc<Self>,bytes:usize)->AllocationReservation{
  self.live.fetch_update(std::sync::atomic::Ordering::AcqRel,std::sync::atomic::Ordering::Acquire,|value|value.checked_add(bytes)).expect("allocation accounting overflow");
  self.budget.charge(bytes);
  AllocationReservation{account:self.clone(),bytes}
 }
 pub fn live_bytes(&self)->usize {self.live.load(std::sync::atomic::Ordering::Acquire)}
 pub fn charge(self:&std::sync::Arc<Self>,ledger:&mut RetainedMemoryLedger){ledger.add_account(self.clone());}
}
pub struct AllocationReservation {account:std::sync::Arc<AllocationAccount>,bytes:usize}
impl AllocationReservation {
 pub fn account(&self)->&std::sync::Arc<AllocationAccount>{&self.account}
 /// Transfer part of an admitted frontier to an independently lived child.
 /// Total live accounting is unchanged, including during the transfer.
 pub fn split_off(&mut self,bytes:usize)->Option<Self>{
  if bytes>self.bytes{return None;}
  self.bytes-=bytes;
  Some(Self{account:self.account.clone(),bytes})
 }
 /// Resize one live reservation without temporarily charging both versions.
 pub fn resize(&mut self,bytes:usize){
  if bytes>self.bytes {let delta=bytes-self.bytes;self.account.live.fetch_update(std::sync::atomic::Ordering::AcqRel,std::sync::atomic::Ordering::Acquire,|value|value.checked_add(delta)).expect("allocation accounting overflow");self.account.budget.charge(delta);}
  else if bytes<self.bytes {let delta=self.bytes-bytes;self.account.live.fetch_sub(delta,std::sync::atomic::Ordering::AcqRel);self.account.budget.release(delta);}
  self.bytes=bytes;
 }
}
impl Drop for AllocationReservation {fn drop(&mut self){self.account.live.fetch_sub(self.bytes,std::sync::atomic::Ordering::AcqRel);self.account.budget.release(self.bytes);}}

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
