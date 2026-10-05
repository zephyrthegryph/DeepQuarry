//! Compiler facade over the output producer's complete, pinned string lookup.
//! It never keeps an independent byte index or licenses negative membership.
use std::collections::HashSet;
use byond_dmb::shared_bytes::SharedBytes;
#[derive(Clone,Default)]
pub(super) struct LiteralLookup{view:dm_output::string_lookup::LookupView}
impl LiteralLookup{
 pub fn from_image(image:&impl dm_output::assembly::AssemblyImage)->Result<Self,String>{Ok(Self{view:image.string_lookup_view().map_err(|e|e.to_string())?})}
 pub fn get<K:AsRef<[u8]>+?Sized>(&self,key:&K)->Result<Option<u32>,String>{self.view.find_first(key.as_ref(),|id|!crate::native_reserved_string_id(id)).map_err(|e|e.to_string())}
 pub fn contains_key<K:AsRef<[u8]>+?Sized>(&self,key:&K)->Result<bool,String>{Ok(self.get(key)?.is_some())}
 pub fn insert(&mut self,key:Vec<u8>,id:u32)->Result<Option<u32>,String>{self.insert_shared(key.into(),id)}
 pub fn insert_shared(&mut self,key:SharedBytes,id:u32)->Result<Option<u32>,String>{let prior=self.get(key.as_slice())?;self.view.append_shared(key,id).map_err(|e|e.to_string())?;Ok(prior)}
 /// Source slot extent bounds optional transports; it is not unique byte count.
 pub fn len(&self)->usize{self.view.extent()}
 pub fn identity(&self)->[u8;32]{self.view.identity()}
 pub fn insertion_reservation_bound(&self,bytes:usize)->usize{dm_output::string_lookup::LookupView::insertion_reservation_bound(bytes)}
 pub fn allocation_bytes(&self)->usize{self.view.allocation_bytes()}
 pub fn shares_account(&self,other:&Self)->bool{self.view.shares_account(&other.view)}
 pub fn charge_retained(&self,ledger:&mut dm_output::retained_memory::RetainedMemoryLedger,_seen:&mut HashSet<usize>){self.view.charge_retained(ledger);}
}
