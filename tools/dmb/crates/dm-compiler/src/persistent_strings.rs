//! Compiler facade over the output producer's complete, pinned string lookup.
//! It never keeps an independent byte index or licenses negative membership.
use std::collections::{HashMap,HashSet};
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
 /// Only explicit legacy adapters may export payloads. The producer rejects
 /// addressed exports instead of accidentally hydrating the cold native path.
 pub fn legacy_rows(&self)->Result<Vec<(SharedBytes,u32)>,String>{if self.view.extent()>65536{return Err("legacy literal export bound; indexed transport required".into());}self.view.legacy_entries(|id|!crate::native_reserved_string_id(id)).map_err(|e|e.to_string())}
 pub fn from_ordered_shared(values:Vec<(SharedBytes,u32)>)->Result<Self,String>{
  if values.len()>2_000_000||values.windows(2).any(|pair|pair[0].0>=pair[1].0){return Err("literal lookup order/count bound".into());}
  let mut values=values;values.sort_unstable_by_key(|(_,id)|*id);
  let mut view=dm_output::string_lookup::LookupView::default();
  for(bytes,id)in values{view.append_shared(bytes,id).map_err(|e|e.to_string())?;}
  Ok(Self{view})
 }
}
impl From<HashMap<Vec<u8>,u32>> for LiteralLookup{fn from(values:HashMap<Vec<u8>,u32>)->Self{values.into_iter().map(|(key,id)|(SharedBytes::from(key),id)).collect::<HashMap<SharedBytes,u32>>().into()}}
impl From<HashMap<SharedBytes,u32>> for LiteralLookup{fn from(values:HashMap<SharedBytes,u32>)->Self{let mut rows:Vec<_>=values.into_iter().collect();rows.sort_unstable_by(|a,b|a.0.cmp(&b.0));Self::from_ordered_shared(rows).expect("validated resident legacy literal assignments")}}
