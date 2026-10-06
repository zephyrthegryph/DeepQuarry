//! Producer-owned immutable keyed maps. Complete pinned shard directories are
//! negative-membership authority; the resident overlay contains authored changes
//! and explicit retractions. Tombstones share the same bounded persistent shards.
//! Shared directory and decoded-leaf caches are each capped at4MiB. Overlay
//! accounting is producer-maintained; cloned persistent overlays conservatively
//! charge their shared allocations independently until their owning ledger dedups.
use super::*;
use dm_work::retained_memory::{AllocationAccount,AllocationReservation,RetainedMemoryLedger,RetainedRegistration};
use serde::de::{DeserializeOwned,MapAccess,SeqAccess,Visitor};
use std::{marker::PhantomData,collections::{HashMap,BTreeSet},sync::{Arc,Mutex}};
const NS:&str="addressed-string-map-v1";
const MERGE_NS:&str="addressed-map-compositions-v1";
#[derive(Serialize,Deserialize)]
struct MergeReceipt {version:u8,destination:[u8;32],source:[u8;32],result:Address}
#[derive(Serialize,Deserialize)]
struct MergeShardReceipt {version:u8,partition:u8,destination:[u8;32],source:[u8;32],count:usize,result:QueryResultDescriptor}
fn merge_shard_identity(descriptor:&QueryResultDescriptor)->io::Result<[u8;32]>{let mut bytes=BoundedBytes::new(64*1024);serde_json::to_writer(&mut bytes,descriptor).map_err(error)?;Ok(Sha256::digest(bytes.into_inner()).into())}
const TAG:&str="$dm-addressed-map-v1";
const ROWS:usize=100_000;
const PAGE:usize=512*1024;
const CACHE:usize=4*1024*1024;
const META:usize=4*1024*1024;
const OVERLAY:usize=32*1024*1024;
fn bad(s:&str)->io::Error{io::Error::new(io::ErrorKind::InvalidData,s)}
#[derive(Clone,Serialize,Deserialize)]
struct PageRef {first:String,last:String,count:usize,result:QueryResultDescriptor,max_key_bytes:usize}
#[derive(Clone,Serialize,Deserialize)]
struct Shard {count:usize,#[serde(deserialize_with="pages")]pages:Vec<PageRef>}
fn pages<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<PageRef>,D::Error>{bounded_vec(d,1023)}
fn shards<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<Option<QueryResultDescriptor>>,D::Error>{bounded_vec(d,256)}
fn bounded_vec<'de,D:serde::Deserializer<'de>,T:Deserialize<'de>>(d:D,max:usize)->Result<Vec<T>,D::Error>{struct B<T>{max:usize,p:PhantomData<T>}impl<'de,T:Deserialize<'de>>Visitor<'de> for B<T>{type Value=Vec<T>;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"bounded map directory")}fn visit_seq<A:SeqAccess<'de>>(self,mut a:A)->Result<Self::Value,A::Error>{let mut rows=Vec::new();while let Some(row)=a.next_element()?{if rows.len()>=self.max{return Err(serde::de::Error::custom("map directory extent"));}rows.push(row);}Ok(rows)}}d.deserialize_seq(B{max,p:PhantomData})}
#[derive(Clone,Serialize,Deserialize)]
struct Root {version:u8,count:usize,#[serde(deserialize_with="shards")]shards:Vec<Option<QueryResultDescriptor>>}
#[derive(Clone,Serialize,Deserialize,Eq,PartialEq)]
struct Address {version:u8,count:usize,root:QueryResultDescriptor}
/// Immutable value producers report their full retained allocation, including
/// capacities. Equality must cover every published value field. Interior
/// mutation that changes this charge is unsupported.
pub trait AddressedValue:Clone+PartialEq+Serialize+DeserializeOwned {fn retained_bytes(&self)->usize;}
impl AddressedValue for u32 {fn retained_bytes(&self)->usize{std::mem::size_of::<Self>()}}
impl AddressedValue for String {fn retained_bytes(&self)->usize{std::mem::size_of::<Self>()+self.capacity()}}
fn shard_charge(shard:&Shard)->usize{std::mem::size_of::<Shard>()+shard.pages.capacity()*std::mem::size_of::<PageRef>()+shard.pages.iter().map(|p|p.first.capacity()+p.last.capacity()+p.result.key().len()+p.result.locator().namespace.capacity()+p.result.locator().name.capacity()+512).sum::<usize>()+128}
// The reservation belongs to the leased payload, not its cache entry. An
// eviction releases cache nodes while outstanding readers retain their charge.
struct Leased<T>{value:T,max_key_bytes:usize,_reservation:AllocationReservation}
impl<T> std::ops::Deref for Leased<T>{type Target=T;fn deref(&self)->&T{&self.value}}
// Payload leases survive eviction in escaped reader Arcs. Cache-only metadata
// records recency and charge; no second key index or unaccounted queue is needed.
struct CacheEntry<V>{value:V,bytes:usize,touched:u64}
struct Cache<K,V>{entries:BTreeMap<K,CacheEntry<V>>,bytes:usize,nodes:AllocationReservation,clock:u64}
impl<K:Ord+Clone,V:Clone> Cache<K,V>{
 fn new(account:&Arc<AllocationAccount>)->Self{Self{entries:BTreeMap::new(),bytes:0,nodes:account.reserve(0),clock:0}}
 fn tick(&mut self)->u64{if self.clock==u64::MAX{for entry in self.entries.values_mut(){entry.touched=0;}self.clock=0;}self.clock+=1;self.clock}
 fn get<Q:Ord+?Sized>(&mut self,key:&Q)->Option<V>where K:std::borrow::Borrow<Q>{let touched=self.tick();self.entries.get_mut(key).map(|entry|{entry.touched=touched;entry.value.clone()})}
 fn contains<Q:Ord+?Sized>(&self,key:&Q)->bool where K:std::borrow::Borrow<Q>{self.entries.contains_key(key)}
 fn node_bytes()->usize{std::mem::size_of::<(K,CacheEntry<V>)>()+128}
 fn charge_nodes(&mut self){self.nodes.resize(self.entries.len().saturating_mul(Self::node_bytes()));}
 fn insert(&mut self,key:K,value:V,bytes:usize){
  // A large demanded row is still returned to its caller, but must not evict
  // the entire useful cache when it cannot itself fit the existing limit.
  if self.entries.contains_key(&key)||bytes.saturating_add(Self::node_bytes())>CACHE{return;}
  while self.bytes.saturating_add(bytes).saturating_add((self.entries.len()+1).saturating_mul(Self::node_bytes()))>CACHE{
   let Some(oldest)=self.entries.iter().min_by_key(|(_,entry)|entry.touched).map(|(key,_)|key.clone())else{break;};
   if let Some(old)=self.entries.remove(&oldest){self.bytes=self.bytes.saturating_sub(old.bytes);}
   self.charge_nodes();
  }
  let touched=self.tick();self.entries.insert(key,CacheEntry{value,bytes,touched});self.bytes+=bytes;self.charge_nodes();
 }
}
enum ReaderOwnership{Pin(RootPin),Parent{root:Key,proof:OwnedChildClosure}}
impl ReaderOwnership{fn root(&self)->&Key{match self{Self::Pin(pin)=>pin.root(),Self::Parent{root,..}=>root}}fn retained_bytes(&self)->usize{match self{Self::Pin(pin)=>pin.retained_bytes(),Self::Parent{root,proof}=>proof.retained_bytes()+root.namespace.capacity()+root.name.capacity()+std::mem::size_of::<Self>()}}}
struct Reader<V> {store:Store,results:QueryResults,root:Root,pin:ReaderOwnership,metadata_bytes:usize,directory_account:Arc<AllocationAccount>,leaf_account:Arc<AllocationAccount>,directories:Mutex<Cache<u8,Arc<Leased<Shard>>>>,leaves:Mutex<Cache<String,Arc<Leased<Vec<(String,V)>> >>>}
/// No dereference/iterator materialization. Keyed reads lease at most one leaf.
pub struct AddressedMap<V:Clone>{overlay:PartitionedStringMap<Option<V>>,address:Option<Address>,reader:Option<Arc<Reader<V>>>,len:usize,overlay_bytes:usize,identity_shards:Mutex<[Option<[u8;32]>;256]>}
impl<V:Clone> Clone for AddressedMap<V>{fn clone(&self)->Self{Self{overlay:self.overlay.clone(),address:self.address.clone(),reader:self.reader.clone(),len:self.len,overlay_bytes:self.overlay_bytes,identity_shards:Mutex::new(*self.identity_shards.lock().unwrap_or_else(|e|e.into_inner()))}}}
impl<V:Clone> Default for AddressedMap<V>{fn default()->Self{Self{overlay:Default::default(),address:None,reader:None,len:0,overlay_bytes:0,identity_shards:Mutex::new([None;256])}}}
impl<V:AddressedValue> From<HashMap<String,V>> for AddressedMap<V>{fn from(rows:HashMap<String,V>)->Self{let mut map=Self::default();for(k,v)in rows{map.overlay_bytes=map.overlay_bytes.saturating_add(k.capacity()+v.retained_bytes()+256);map.overlay.insert(k,Some(v));}map.len=map.overlay.len();map}}
impl<V:AddressedValue> AddressedMap<V>{
 pub fn len(&self)->usize{self.len}
 pub fn is_empty(&self)->bool{self.len==0}
 /// Conservative producer proof: authenticated immutable shard descriptors
 /// plus exact current overlay values/retractions. Different representations
 /// may miss reuse; an unbound addressed descriptor is never proof authority.
 pub fn producer_identity(&self)->io::Result<[u8;32]>{
  if self.address.is_some(){self.reader()?;}
  let mut cache=self.identity_shards.lock().unwrap_or_else(|e|e.into_inner());
  let mut root=Sha256::new();root.update(b"addressed-map-producer-identity-v2");root.update((self.len as u64).to_le_bytes());
  for id in 0..256u16{
   let digest=self.producer_shard_identity(id as u8,&mut cache)?;
   root.update(digest);
  }
  Ok(root.finalize().into())
 }
 /// Exact proof for the partition containing this key, including negative
 /// membership. Uses the same immutable descriptors and cached overlay proof
 /// as the whole producer identity; unrelated partitions are not visited.
 pub fn producer_partition_identity(&self,key:&str)->io::Result<[u8;32]>{
  if key.len()>16384{return Err(bad("map key bound"));}
  if self.address.is_some(){self.reader()?;}
  let mut cache=self.identity_shards.lock().unwrap_or_else(|e|e.into_inner());
  self.producer_shard_identity(PartitionedStringMap::<V>::partition_for(key),&mut cache)
 }
 fn producer_shard_identity(&self,id:u8,cache:&mut [Option<[u8;32]>;256])->io::Result<[u8;32]>{
  if let Some(digest)=cache[id as usize]{return Ok(digest);}
    let mut encoded_total=0u64;let mut hash=Sha256::new();hash.update(b"addressed-map-producer-shard-v2");hash.update((id as u16).to_le_bytes());
    if let Some(reader)=&self.reader{
     if let Some(descriptor)=&reader.root.shards[id as usize]{
      hash.update([1]);let mut part=Sha256::new();let mut sink=IdentityWriter{hash:&mut part,bytes:0};
      serde_json::to_writer(&mut sink,descriptor).map_err(error)?;encoded_total=sink.bytes;drop(sink);hash.update(encoded_total.to_le_bytes());hash.update(part.finalize());
     }else{hash.update([0]);}
    }else{hash.update([0]);}
    let rows=self.overlay.partition(id as u8);hash.update((rows.len() as u64).to_le_bytes());
    for(key,value)in rows{
     encoded_total=encoded_total.checked_add(key.len()as u64+9).filter(|bytes|*bytes<=OVERLAY as u64).ok_or_else(||bad("map identity shard extent"))?;
     hash.update((key.len() as u64).to_le_bytes());hash.update(key.as_bytes());
     if let Some(value)=value{hash.update([1]);let mut part=Sha256::new();let mut sink=IdentityWriter{hash:&mut part,bytes:0};serde_json::to_writer(&mut sink,value).map_err(error)?;let length=sink.bytes;drop(sink);encoded_total=encoded_total.checked_add(length).filter(|bytes|*bytes<=OVERLAY as u64).ok_or_else(||bad("map identity shard extent"))?;hash.update(length.to_le_bytes());hash.update(part.finalize());}
     else{hash.update([0]);}
    }
  let digest:[u8;32]=hash.finalize().into();cache[id as usize]=Some(digest);Ok(digest)
 }
 fn invalidate_identity(&mut self,key:&str){self.identity_shards.get_mut().unwrap_or_else(|e|e.into_inner())[PartitionedStringMap::<V>::partition_for(key)as usize]=None;}
 pub fn ownership_key(&self)->Option<Key>{self.address.as_ref().map(|a|a.root.locator())}
 /// Exact producer partition difference, available only after complete root
 /// binding and before any resident overlay mutation. Unknown is not empty.
 /// Physical descriptor changes conservatively select a partition even when
 /// its semantic values happen to be unchanged.
 pub fn changed_partitions(&self,previous:&Self)->Option<[u64;4]>{
  if !self.overlay.is_empty()||!previous.overlay.is_empty(){return None;}
  let current_address=self.address.as_ref()?;let previous_address=previous.address.as_ref()?;
  if current_address.version!=1||previous_address.version!=1{return None;}
  let current=self.reader.as_ref()?;let old=previous.reader.as_ref()?;
  if current.root.version!=1||old.root.version!=1||current.root.shards.len()!=256||old.root.shards.len()!=256{return None;}
  let mut changed=[0u64;4];
  for id in 0..256{
   let same=match (&current.root.shards[id],&old.root.shards[id]){
    (None,None)=>true,
    (Some(a),Some(b))=>a.locator()==b.locator()&&a.key()==b.key()&&a.digest()==b.digest(),
    _=>false,
   };
   if !same{changed[id/64]|=1u64<<(id%64);}
  }
  Some(changed)
 }

 /// Exact cached producer partition comparison, including resident overlays.
 /// Unlike captured-directory comparison this does not require a capture just
 /// to discover which named dependencies may have changed. Representation
 /// differences can conservatively select extra partitions. Read/extent errors
 /// are required failures; callers may choose an explicitly broad fallback.
 pub fn changed_producer_partitions(&self,previous:&Self)->io::Result<[u64;4]>{
  if let Some(changed)=self.changed_partitions(previous){return Ok(changed);}
  if self.address.is_some(){self.reader()?;}if previous.address.is_some(){previous.reader()?;}
  let mut changed=[0u64;4];
  // Acquire locks separately: comparing a map with itself must not deadlock.
  for id in 0..256u16{
   let current={let mut cache=self.identity_shards.lock().unwrap_or_else(|error|error.into_inner());self.producer_shard_identity(id as u8,&mut cache)?};
   let old={let mut cache=previous.identity_shards.lock().unwrap_or_else(|error|error.into_inner());previous.producer_shard_identity(id as u8,&mut cache)?};
   if current!=old{changed[id as usize/64]|=1u64<<(id as usize%64);}
  }Ok(changed)
 }

 pub fn retained_bytes(&self)->usize{std::mem::size_of::<Self>()+self.overlay.backing_metadata_bytes()+self.overlay_bytes+1024+self.reader.as_ref().map_or(0,|reader|reader.metadata_bytes+reader.pin.retained_bytes()+reader.directory_account.live_bytes()+reader.leaf_account.live_bytes())}
 /// Snapshot registration: overlay/frontier is immutable for this ledger
 /// lifetime; decoded reader caches are shared live accounts, including leases.
 /// Keep this map snapshot alive and unchanged until removing its registration;
 /// mutable producers register a retained clone, never a moving overlay charge.
 pub fn charge_retained(&self,ledger:&mut RetainedMemoryLedger){
  ledger.add_owned(std::mem::size_of::<Self>()+self.overlay.backing_metadata_bytes()+self.overlay_bytes+1024);
  if let Some(reader)=&self.reader{
   ledger.add_shared(Arc::as_ptr(reader),reader.metadata_bytes+reader.pin.retained_bytes());
   reader.directory_account.charge(ledger);reader.leaf_account.charge(ledger);
  }
 }
 pub fn retained_registration(&self)->RetainedRegistration{let mut ledger=RetainedMemoryLedger::default();self.charge_retained(&mut ledger);ledger.into_registration()}
 /// The serialized locator is a request, never an ownership proof.
 pub fn source_root(&self)->Option<Key>{self.address.as_ref().map(|address|address.root.locator())}
 /// Reuse an accepted immutable parent's live child protection. Descriptor,
 /// current HEAD, payload SHA and complete directory validation remain required.
 pub fn bind_with_parent(&mut self,store:&Store,stage:&ProducerStage,proof:&OwnedChildClosure)->io::Result<()>{self.bind_inner(store,Some((stage,proof)))}
 pub fn bind(&mut self,store:&Store)->io::Result<()>{self.bind_inner(store,None)}
 fn bind_inner(&mut self,store:&Store,parent:Option<(&ProducerStage,&OwnedChildClosure)>)->io::Result<()>{let Some(address)=&self.address else{return Ok(())};if self.reader.is_some(){return Ok(())}if address.version!=1||address.count>ROWS{return Err(bad("addressed map header"));}let results=QueryResults::new(store.clone(),NS)?;results.validate_descriptor(&address.root)?;let witness=store.witness_many(&[address.root.locator()],4096,None)?.pop().ok_or_else(||bad("map root witness"))?;if witness.value_digest.is_none(){return Err(bad("map root missing"));}let pin=if let Some((_,proof))=parent.filter(|(stage,proof)|proof.covers(store,stage,&witness.key)){ReaderOwnership::Parent{root:witness.key.clone(),proof:proof.clone()}}else{ReaderOwnership::Pin(store.pin_named_root(&witness,None)?)};let raw=results.read_many(&[address.root.clone()],1024*1024,1024*1024,None)?.pop().flatten().ok_or_else(||bad("map root missing"))?;let root:Root=serde_json::from_slice(&raw).map_err(error)?;if address.root.key()!=format!("root:{:x}",Sha256::digest(raw.as_slice()))||root.version!=1||root.count!=address.count||root.shards.len()!=256{return Err(bad("map complete shard directory"));}for d in root.shards.iter().flatten(){results.validate_descriptor(d)?;}*self.identity_shards.get_mut().unwrap_or_else(|e|e.into_inner())=[None;256];let directory_account=Arc::new(AllocationAccount::default());let leaf_account=Arc::new(AllocationAccount::default());self.reader=Some(Arc::new(Reader{store:store.clone(),results,root,pin,metadata_bytes:raw.capacity()*4+std::mem::size_of::<Reader<V>>()+64,directories:Mutex::new(Cache::new(&directory_account)),leaves:Mutex::new(Cache::new(&leaf_account)),directory_account,leaf_account}));Ok(())}
 /// Share an already authenticated immutable reader only for the complete same
 /// descriptor in the actual same Store. The shared Arc carries its live pin,
 /// decoded directory and cache accounting; matching a count or digest alone
 /// never supplies ownership or negative-membership authority.
 pub fn bind_from_same_source(&mut self,store:&Store,source:&Self)->io::Result<bool>{
  if !self.overlay.is_empty()||!source.overlay.is_empty(){return Ok(false);}
  let (Some(address),Some(original),Some(reader))=(&self.address,&source.address,&source.reader)else{return Ok(false);};
  if !reader.store.same_store(store){return Ok(false);}
  if address.version!=1||address.count>ROWS||address.count!=self.len{return Err(bad("addressed map header"));}
  reader.results.validate_descriptor(&address.root)?;
  if address!=original{return Ok(false);}
  if source.len!=address.count||reader.root.version!=1||reader.root.count!=address.count||reader.pin.root()!=&address.root.locator(){return Err(bad("shared addressed map reader identity"));}
  self.reader=Some(Arc::clone(reader));
  *self.identity_shards.get_mut().unwrap_or_else(|e|e.into_inner())=[None;256];
  Ok(true)
 }
 fn reader(&self)->io::Result<&Reader<V>>{self.reader.as_deref().ok_or_else(||bad("addressed map not bound"))}
 fn bytes(reader:&Reader<V>,d:&QueryResultDescriptor)->io::Result<Arc<Vec<u8>>>{Ok(Arc::new(reader.results.read_many(&[d.clone()],1024*1024,1024*1024,None)?.pop().flatten().ok_or_else(||bad("map member missing"))?))}
 fn decode_shard(reader:&Reader<V>,d:&QueryResultDescriptor)->io::Result<Shard>{Self::decode_shard_raw(reader,d,Self::bytes(reader,d)?)}
 fn decode_shard_raw(reader:&Reader<V>,d:&QueryResultDescriptor,raw:Arc<Vec<u8>>)->io::Result<Shard>{if d.key()!=format!("shard:{:x}",Sha256::digest(raw.as_slice())){return Err(bad("map shard identity"));}let shard:Shard=serde_json::from_slice(&raw).map_err(error)?;if shard.count==0||shard.count>ROWS||shard.pages.is_empty()||shard.pages.len()>1023||shard.pages.iter().any(|p|p.count==0||p.count>4096||p.first.len()>16384||p.last.len()>16384||p.first>p.last||(p.max_key_bytes>16384||p.max_key_bytes<p.first.len()||p.max_key_bytes<p.last.len()))||shard.pages.windows(2).any(|w|w[0].last>=w[1].first)||shard.pages.iter().map(|p|p.count).sum::<usize>()!=shard.count{return Err(bad("map shard shape"));}for p in &shard.pages{reader.results.validate_descriptor(&p.result)?;}Ok(shard)}
 fn shard(&self,id:u8)->io::Result<Option<Arc<Leased<Shard>>>>{if self.address.is_none(){return Ok(None)}let reader=self.reader()?;if let Some(shard)=reader.directories.lock().unwrap_or_else(|e|e.into_inner()).get(&id){return Ok(Some(shard));}let Some(d)=&reader.root.shards[id as usize]else{return Ok(None)};let mut reservation=reader.directory_account.reserve(CACHE+1024*1024);let shard=Self::decode_shard(reader,d)?;let charge=shard_charge(&shard);reservation.resize(charge);let shard=Arc::new(Leased{value:shard,max_key_bytes:0,_reservation:reservation});let mut cache=reader.directories.lock().unwrap_or_else(|e|e.into_inner());cache.insert(id,shard.clone(),charge);Ok(Some(shard))}
 fn leaf(&self,id:u8,p:&PageRef)->io::Result<Arc<Leased<Vec<(String,V)>>>>{let reader=self.reader()?;if let Some(rows)=reader.leaves.lock().unwrap_or_else(|e|e.into_inner()).get(p.result.key()){if p.max_key_bytes!=rows.max_key_bytes{return Err(bad("map cached leaf key bound"));}return Ok(rows);}let reservation=reader.leaf_account.reserve(CACHE+1024*1024);let raw=Self::bytes(reader,&p.result)?;Self::leaf_raw(reader,id,p,raw,reservation)}
 fn leaf_raw(reader:&Reader<V>,id:u8,p:&PageRef,raw:Arc<Vec<u8>>,mut reservation:AllocationReservation)->io::Result<Arc<Leased<Vec<(String,V)>>>>{if raw.len()>PAGE||p.result.key()!=format!("leaf:{:x}",Sha256::digest(raw.as_slice())){return Err(bad("map leaf payload/identity bound"));}let mut deserializer=serde_json::Deserializer::from_slice(&raw);struct Leaves<T>(PhantomData<T>);impl<'de,T:Deserialize<'de>>Visitor<'de> for Leaves<T>{type Value=Vec<(String,T)>;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"bounded sorted map leaf")}fn visit_seq<A:SeqAccess<'de>>(self,mut a:A)->Result<Self::Value,A::Error>{let mut rows=Vec::new();while let Some((k,v))=a.next_element::<(String,T)>()?{if rows.len()>=4096||k.len()>16384{return Err(serde::de::Error::custom("map leaf extent"));}rows.push((k,v));}Ok(rows)}}let rows=serde::Deserializer::deserialize_seq(&mut deserializer,Leaves::<V>(PhantomData)).map_err(error)?;deserializer.end().map_err(error)?;let max_key_bytes=rows.iter().map(|row|row.0.len()).max().unwrap_or(0);if p.max_key_bytes!=max_key_bytes||rows.len()!=p.count||rows.first().map(|r|&r.0)!=Some(&p.first)||rows.last().map(|r|&r.0)!=Some(&p.last)||rows.iter().any(|r|PartitionedStringMap::<V>::partition_for(&r.0)!=id)||rows.windows(2).any(|r|r[0].0>=r[1].0){return Err(bad("map leaf ordered coverage"));}let charge=rows.capacity()*std::mem::size_of::<(String,V)>()+rows.iter().map(|(k,v)|k.capacity()+v.retained_bytes()).sum::<usize>()+p.result.key().len()+128;drop(raw);reservation.resize(charge);let rows=Arc::new(Leased{value:rows,max_key_bytes,_reservation:reservation});let mut leaves=reader.leaves.lock().unwrap_or_else(|e|e.into_inner());leaves.insert(p.result.key().to_owned(),rows.clone(),charge);Ok(rows)}
 /// Demand exact keyed results in original request order. Batches share the
 /// ordinary authenticated directory/leaf decoder and cache ownership.
 pub fn get_many(&self,keys:&[&str])->io::Result<Vec<Option<V>>>{
  const REQUEST:usize=1024*1024;const OUTPUT:usize=4*1024*1024;
  if keys.len()>1024||keys.iter().any(|key|key.len()>16384)||keys.iter().try_fold(keys.len().saturating_mul(256),|sum,key|sum.checked_add(key.len())).is_none_or(|sum|sum>REQUEST){return Err(io::Error::new(io::ErrorKind::InvalidInput,"map keyed batch request bound"));}
  let initial_charge=keys.len().checked_mul(std::mem::size_of::<Option<V>>()).filter(|charge|*charge<=OUTPUT).ok_or_else(||io::Error::new(io::ErrorKind::InvalidInput,"map keyed batch output shape bound"))?;let mut output=vec![None;keys.len()];let mut charge=initial_charge;
  let mut pending=BTreeMap::<u8,Vec<usize>>::new();
  for(index,key)in keys.iter().enumerate(){if let Some(value)=self.overlay.get(key){if let Some(value)=value{charge=charge.checked_add(value.retained_bytes()).ok_or_else(||bad("map batch value charge overflow"))?;if charge>OUTPUT{return Err(io::Error::new(io::ErrorKind::InvalidInput,"map keyed batch output bound"));}output[index]=Some(value.clone());}}else if self.address.is_some(){pending.entry(PartitionedStringMap::<V>::partition_for(key)).or_default().push(index);}}
  if pending.is_empty(){return Ok(output)}let reader=self.reader()?;
  let partitions=pending.keys().copied().collect::<Vec<_>>();
  for window in partitions.chunks(4){
   let missing=window.iter().filter_map(|id|{if reader.directories.lock().unwrap_or_else(|e|e.into_inner()).contains(id){None}else{reader.root.shards[*id as usize].as_ref().map(|d|(*id,d.clone()))}}).collect::<Vec<_>>();
   if !missing.is_empty(){let descriptors=missing.iter().map(|(_,d)|d.clone()).collect::<Vec<_>>();let _transport=reader.directory_account.reserve(5*1024*1024);let raw=reader.results.read_many(&descriptors,1024*1024,4*1024*1024,None)?;if raw.len()!=missing.len(){return Err(bad("map batch directory coverage"));}
    for((id,d),raw)in missing.into_iter().zip(raw){let raw=Arc::new(raw.ok_or_else(||bad("map member missing"))?);let mut reservation=reader.directory_account.reserve(CACHE+1024*1024);let value=Self::decode_shard_raw(reader,&d,raw)?;let bytes=shard_charge(&value);reservation.resize(bytes);let shard=Arc::new(Leased{value,max_key_bytes:0,_reservation:reservation});let mut cache=reader.directories.lock().unwrap_or_else(|e|e.into_inner());cache.insert(id,shard,bytes);}

   }
   for id in window{let Some(shard)=self.shard(*id)?else{continue};let mut pages=BTreeMap::<usize,Vec<usize>>::new();for index in &pending[id]{let key=keys[*index];let at=shard.pages.partition_point(|page|page.last.as_str()<key);if shard.pages.get(at).is_some_and(|page|page.first.as_str()<=key){pages.entry(at).or_default().push(*index);}}
    let selected=pages.keys().copied().collect::<Vec<_>>();for leaf_window in selected.chunks(4){let missing=leaf_window.iter().filter(|at|!reader.leaves.lock().unwrap_or_else(|e|e.into_inner()).contains(shard.pages[**at].result.key())).copied().collect::<Vec<_>>();
     let descriptors=missing.iter().map(|at|shard.pages[*at].result.clone()).collect::<Vec<_>>();let _transport=reader.leaf_account.reserve(descriptors.len().saturating_mul(PAGE).saturating_add(PAGE));let raw=if descriptors.is_empty(){Vec::new()}else{reader.results.read_many(&descriptors,PAGE,4*PAGE,None)?};if raw.len()!=missing.len(){return Err(bad("map batch leaf coverage"));}let mut loaded=missing.into_iter().zip(raw).collect::<BTreeMap<_,_>>();
     for at in leaf_window{let page=&shard.pages[*at];let rows=match loaded.remove(at){Some(raw)=>Self::leaf_raw(reader,*id,page,Arc::new(raw.ok_or_else(||bad("map member missing"))?),reader.leaf_account.reserve(CACHE+1024*1024))?,None=>self.leaf(*id,page)?};for index in &pages[at]{if let Ok(row)=rows.binary_search_by(|row|row.0.as_str().cmp(keys[*index])){charge=charge.checked_add(rows[row].1.retained_bytes()).ok_or_else(||bad("map batch value charge overflow"))?;if charge>OUTPUT{return Err(io::Error::new(io::ErrorKind::InvalidInput,"map keyed batch output bound"));}output[*index]=Some(rows[row].1.clone());}}}
    }
   }
  }Ok(output)
 }

 /// Reconcile a complete resident producer against this pinned complete source.
 /// The caller supplies the entire current domain, including absence. Matching
 /// current rows authenticate old physical page bytes without demanding old V.
 pub fn reconcile_complete(&self,current:&Self)->io::Result<Self>{
  if current.address.is_some()||current.reader.is_some()||current.overlay_bytes>OVERLAY||current.len>ROWS||current.overlay.len()!=current.len||current.overlay.iter().any(|(_,value)|value.is_none()){return Err(io::Error::new(io::ErrorKind::Unsupported,"map reconciliation needs complete resident producer"));}
  if self.address.is_none(){return Ok(current.clone())}if !self.overlay.is_empty(){return Err(io::Error::new(io::ErrorKind::Unsupported,"map reconciliation needs clean accepted source"));}self.reader()?;
  struct PageHash{hash:Sha256,bytes:usize,exceeded:bool}
  impl io::Write for PageHash{fn write(&mut self,bytes:&[u8])->io::Result<usize>{let Some(total)=self.bytes.checked_add(bytes.len()).filter(|n|*n<=PAGE)else{self.exceeded=true;return Err(io::Error::new(io::ErrorKind::InvalidInput,"map current page shape bound"));};self.bytes=total;self.hash.update(bytes);Ok(bytes.len())}fn flush(&mut self)->io::Result<()>{Ok(())}}
  let mut result=self.clone();
  for id in 0..=u8::MAX{
   let values=current.overlay.partition(id);let old=self.shard(id)?;
   let equal=if let Some(old)=&old{
    if values.len()!=old.count{false}else{
     let mut rows=values.iter().peekable();let mut equal=true;
     for page in &old.pages{
      let mut selected=Vec::<(&str,&V)>::with_capacity(page.count);
      for _ in 0..page.count{let Some((key,value))=rows.next()else{equal=false;break;};selected.push((key.as_str(),value.as_ref().ok_or_else(||bad("current complete map tombstone"))?));}
      if !equal||selected.first().map(|row|row.0)!=Some(page.first.as_str())||selected.last().map(|row|row.0)!=Some(page.last.as_str()){equal=false;break;}
      let mut digest=PageHash{hash:Sha256::new(),bytes:0,exceeded:false};
      if let Err(error)=serde_json::to_writer(&mut digest,&selected){if digest.exceeded{equal=false;break;}return Err(io::Error::other(error));}
      if page.result.key()!=format!("leaf:{:x}",digest.hash.finalize()){equal=false;break;}
     }equal&&rows.next().is_none()
    }
   }else{values.is_empty()};
   if equal{continue;}
   // Only changed partitions demand old payloads. All mutations affect this
   // unpublished clone; failure leaves both accepted input producers intact.
   self.visit_shard(id,&mut|key,_|{if !values.contains_key(key){result.remove(key)?;}Ok(())})?;
   for(key,value)in values{let value=value.as_ref().ok_or_else(||bad("current complete map tombstone"))?;if self.get(key)?.as_ref()!=Some(value){result.insert(key.clone(),value.clone())?;}}
  }
  if result.len!=current.len{return Err(bad("complete map reconciliation count"));}Ok(result)
 }

 pub fn get(&self,key:&str)->io::Result<Option<V>>{if key.len()>16384{return Err(bad("map key bound"));}if let Some(v)=self.overlay.get(key){return Ok(v.clone())}let id=PartitionedStringMap::<V>::partition_for(key);let Some(shard)=self.shard(id)?else{return Ok(None)};let at=shard.pages.partition_point(|p|p.last.as_str()<key);let Some(p)=shard.pages.get(at).filter(|p|p.first.as_str()<=key)else{return Ok(None)};let rows=self.leaf(id,p)?;Ok(rows.binary_search_by(|r|r.0.as_str().cmp(key)).ok().map(|i|rows[i].1.clone()))}
 fn overlay_charge(&self,key:&str)->usize{
  self.overlay.partition(PartitionedStringMap::<V>::partition_for(key)).get_key_value(key)
   .map_or(0,|(key,value)|key.capacity()+value.as_ref().map_or(0,AddressedValue::retained_bytes)+256)
 }
 pub fn insert(&mut self,key:String,value:V)->io::Result<Option<V>>{
  if key==TAG||key.len()>16384{return Err(bad("map reserved/oversized key"));}
  let old=self.get(&key)?;
  // Reasserting an exact value preserves its immutable producer partition.
  // Do not create an overlay or revoke proofs for a semantic no-op.
  if old.as_ref()==Some(&value){return Ok(old);}
  let charge=self.overlay_bytes.saturating_sub(self.overlay_charge(&key)).saturating_add(key.capacity()+value.retained_bytes()+256);
  if charge>OVERLAY{return Err(bad("map overlay allocation bound"));}
  if old.is_none()&&self.len>=ROWS{return Err(bad("map row bound"));}
  if old.is_none(){self.len+=1;}
  self.invalidate_identity(&key);self.overlay.insert(key,Some(value));self.overlay_bytes=charge;Ok(old)
 }
 /// A demanded authenticated previous value authorizes retraction. Tombstones
 /// suppress the immutable prefix; they never manufacture an absent disk row.
 /// Read/budget failures occur before mutation and preserve the accepted map.
 pub fn remove(&mut self,key:&str)->io::Result<Option<V>>{
  if key==TAG||key.len()>16384{return Err(bad("map reserved/oversized key"));}
  let old=self.get(key)?;if old.is_none(){return Ok(None);}
  let next_len=self.len.checked_sub(1).ok_or_else(||bad("map removal extent"))?;
  let previous_charge=self.overlay_charge(key);
  if self.address.is_none(){
   self.overlay.remove(key);self.overlay_bytes=self.overlay_bytes.saturating_sub(previous_charge);
  }else{
   let owned=key.to_owned();
   let charge=self.overlay_bytes.saturating_sub(previous_charge).saturating_add(owned.capacity()+256);
   if charge>OVERLAY{return Err(bad("map overlay allocation bound"));}
   self.overlay.insert(owned,None);self.overlay_bytes=charge;
  }
  self.invalidate_identity(key);self.len=next_len;Ok(old)
 }
 fn visit_shard(&self,id:u8,visitor:&mut dyn FnMut(&str,&V)->io::Result<()>)->io::Result<()>{
  let overlay=self.overlay.partition(id);let mut additions=overlay.iter().peekable();
  if let Some(shard)=self.shard(id)?{for p in &shard.pages{for(k,v)in self.leaf(id,p)?.iter(){
   while additions.peek().is_some_and(|(key,_)|key.as_str()<k.as_str()){
    let(key,value)=additions.next().unwrap();if let Some(value)=value{visitor(key,value)?;}
   }
   if additions.peek().is_some_and(|(key,_)|key.as_str()==k.as_str()){
    let(key,value)=additions.next().unwrap();if let Some(value)=value{visitor(key,value)?;}
   }else{visitor(k,v)?;}
  }}}
  for(k,v)in additions{if let Some(value)=v{visitor(k,value)?;}}Ok(())
 }
 pub fn visit(&self,visitor:&mut dyn FnMut(&str,&V)->io::Result<()>)->io::Result<()>{for id in 0..256{self.visit_shard(id as u8,visitor)?;}Ok(())}
 /// Source-over-destination composition under the same live Store authority.
 /// False leaves the destination untouched and requests the existing resident
 /// or foreign-store path. Required storage/corruption errors never become false.
 /// Adopted shards are licensed by actual pinned source roots, not key heuristics.
 pub fn merge_owned(&mut self,source:&Self)->io::Result<bool>{
  if self.len>ROWS||source.len>ROWS||self.overlay_bytes>OVERLAY||source.overlay_bytes>OVERLAY{return Err(bad("map merge extent"));}
  if self.address.is_some(){self.reader()?;}if source.address.is_some(){source.reader()?;}
  let(Some(left),Some(right))=(&self.reader,&source.reader)else{return Ok(false)};
  if !left.store.same_store(&right.store){return Ok(false);}
  let destination_identity=self.producer_identity()?;let source_identity=source.producer_identity()?;
  if source.is_empty()||destination_identity==source_identity{return Ok(true);}
  let store=left.store.clone();
  let mut pair=Sha256::new();pair.update(b"addressed-map-source-over-destination-v1");pair.update(destination_identity);pair.update(source_identity);
  let name=format!("{:x}",pair.finalize());let receipts=PackedRecords::new(store.clone(),MERGE_NS)?;
  // An optional collectible selector is pinned before its bytes are read. The
  // resulting map then acquires its own complete root pin before replacement.
  if let Some(_selector_pin)=receipts.pin(&name,None)?{
   let raw=receipts.read_many(std::slice::from_ref(&name),64*1024,64*1024,None)?.pop().flatten().ok_or_else(||bad("map composition receipt missing"))?;
   let receipt:MergeReceipt=serde_json::from_slice(&raw).map_err(error)?;
   if receipt.version!=1||receipt.destination!=destination_identity||receipt.source!=source_identity||receipt.result.version!=1||receipt.result.count>ROWS{return Err(bad("map composition receipt authority"));}
   let mut result=Self{len:receipt.result.count,address:Some(receipt.result),..Self::default()};result.bind(&store)?;
   if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE addressed map merge: memo_hit=1 collision_rows=0 rows={}",result.len);}
   *self=result;return Ok(true);
  }
  let stage=store.begin_producer_stage(None)?;
  // Fixed composition vectors and <=32 bounded receipt encoders share the
  // existing metadata scratch bound, charged through the original live reader.
  let _composition_metadata=left.directory_account.reserve(META);
  // Each normalized root is pinned before its source overlay can be dropped.
  // Its writer-authenticated root can be reclaimed on failed composition.
  let destination=if self.overlay.is_empty(){self.clone()}else{let(map,_)=self.capture_owned(&store,&stage)?;map.mark_merge_root(&store)?;map};
  let incoming=if source.overlay.is_empty(){source.clone()}else{let(map,_)=source.capture_owned(&store,&stage)?;map.mark_merge_root(&store)?;map};
  let mut working=destination.clone();let mut adopted=Vec::new();let mut added=0usize;let mut collision_rows=0usize;
  let mut composed=Vec::new();let mut pending_receipts=Vec::new();let mut removed_count=0usize;let mut composed_count=0usize;let mut equal_leaf_pages=0usize;let mut equal_leaf_rows=0usize;
  for id in 0..256u16{
   let Some(incoming_descriptor)=incoming.reader()?.root.shards[id as usize].as_ref()else{continue};
   match destination.reader()?.root.shards[id as usize].as_ref(){
    None=>{
     let shard=incoming.shard(id as u8)?.ok_or_else(||bad("map merge source shard missing"))?;
     added=added.checked_add(shard.count).ok_or_else(||bad("map merge count overflow"))?;
     adopted.push((id as usize,incoming_descriptor.clone()));
    },
    Some(previous)if previous.locator()==incoming_descriptor.locator()&&previous.key()==incoming_descriptor.key()&&previous.digest()==incoming_descriptor.digest()=>{},
    Some(previous)=>{
     let destination_id=merge_shard_identity(previous)?;let source_id=merge_shard_identity(incoming_descriptor)?;
     let mut pair=Sha256::new();pair.update(b"addressed-map-source-over-destination-shard-v1");pair.update([id as u8]);pair.update(destination_id);pair.update(source_id);
     let shard_name=format!("shard:{:x}",pair.finalize());
     if let Some(_pin)=receipts.pin(&shard_name,None)?{
      let raw=receipts.read_many(std::slice::from_ref(&shard_name),64*1024,64*1024,None)?.pop().flatten().ok_or_else(||bad("map shard composition receipt missing"))?;
      let receipt:MergeShardReceipt=serde_json::from_slice(&raw).map_err(error)?;
      if receipt.version!=1||receipt.partition!=id as u8||receipt.destination!=destination_id||receipt.source!=source_id||receipt.count==0||receipt.count>ROWS{return Err(bad("map shard composition authority"));}
      incoming.reader()?.results.validate_descriptor(&receipt.result)?;
      let _scratch=incoming.reader()?.directory_account.reserve(CACHE+1024*1024);
      let decoded=Self::decode_shard(incoming.reader()?,&receipt.result)?;
      if decoded.count!=receipt.count{return Err(bad("map composed shard extent"));}drop(decoded);drop(_scratch);
      // Transfer the exact complete result while its selector pin is live.
      // No decoded source leaf rows are needed for an unchanged composition.
      let key=receipt.result.locator();let witnesses=store.witness_many(std::slice::from_ref(&key),4096,None)?;
      if witnesses.len()!=1||witnesses[0].value_digest.is_none()||stage.retain_named(&witnesses,None)?!=Commit::Applied{return Err(bad("map shard composition ownership conflict"));}
      let count=destination.shard(id as u8)?.ok_or_else(||bad("map destination shard missing"))?.count;
      if receipt.count<count{return Err(bad("map composition lost destination rows"));}
      removed_count=removed_count.checked_add(count).ok_or_else(||bad("map composition count overflow"))?;
      composed_count=composed_count.checked_add(receipt.count).ok_or_else(||bad("map composition count overflow"))?;
      composed.push((id as usize,receipt.result,receipt.count));
     }else{
      // Normalization removed all source overlays. Equal complete leaf
      // receipts authenticate the same ordered keys and published values in
      // both sources; those keys need neither hydration nor reinsertion.
      if !incoming.overlay.partition(id as u8).is_empty(){return Err(bad("map collision source overlay"));}
      let source_shard=incoming.shard(id as u8)?.ok_or_else(||bad("map collision source missing"))?;
      let destination_shard=destination.shard(id as u8)?.ok_or_else(||bad("map collision destination missing"))?;
      for page in &source_shard.pages{
       let equal=destination_shard.pages.binary_search_by(|candidate|candidate.first.cmp(&page.first)).ok().is_some_and(|at|{
        let previous=&destination_shard.pages[at];previous.last==page.last&&previous.count==page.count&&previous.result.locator()==page.result.locator()&&previous.result.key()==page.result.key()&&previous.result.digest()==page.result.digest()
       });
       if equal{equal_leaf_pages+=1;equal_leaf_rows+=page.count;continue;}
       for(key,value)in incoming.leaf(id as u8,page)?.iter(){working.insert(key.clone(),value.clone())?;collision_rows+=1;}
      }
      pending_receipts.push((id as u8,shard_name,destination_id,source_id));
     }
    },
   }
  }
  let merged_count=working.len.checked_sub(removed_count).and_then(|count|count.checked_add(composed_count)).and_then(|count|count.checked_add(added)).filter(|count|*count<=ROWS).ok_or_else(||bad("map merge row bound"))?;
  let complete=if working.overlay.is_empty(){working}else{let(map,_)=working.capture_owned(&store,&stage)?;map.mark_merge_root(&store)?;map};
  let adopted_count=adopted.len();let reused_compositions=composed.len();
  let result=if adopted.is_empty()&&composed.is_empty(){complete}else{
   let mut root=complete.reader()?.root.clone();root.count=merged_count;
   for(id,descriptor)in adopted{if root.shards[id].is_some(){return Err(bad("map merge adoption overlap"));}root.shards[id]=Some(descriptor);}
   for(id,descriptor,_)in composed{if root.shards[id].is_none(){return Err(bad("map composition replacement missing"));}root.shards[id]=Some(descriptor);}
   // Both old pins remain live until all child witnesses have entered this
   // stage and the exact composed root has acquired its own pin.
   let children:Vec<_>=root.shards.iter().flatten().map(QueryResultDescriptor::locator).collect();
   for keys in children.chunks(64){
    let retain=|witnesses:Vec<ReadWitness>|->io::Result<()>{if witnesses.len()!=keys.len()||witnesses.iter().any(|w|w.value_digest.is_none())||stage.retain_named(&witnesses,None)?!=Commit::Applied{return Err(bad("map merge ownership conflict"));}Ok(())};
    match store.witness_many(keys,64*1024,None){
     Ok(witnesses)=>retain(witnesses)?,
     Err(error)if error.kind()==io::ErrorKind::InvalidInput=>{for key in keys{let witnesses=store.witness_many(std::slice::from_ref(key),4096,None)?;if witnesses.len()!=1||witnesses[0].value_digest.is_none()||stage.retain_named(&witnesses,None)?!=Commit::Applied{return Err(bad("map merge ownership conflict"));}}},
     Err(error)=>return Err(error),
    }
   }
   let(map,_)=Self::publish_root_directory(&store,&stage,root)?;map.mark_merge_root(&store)?;map
  };
  if result.len!=merged_count{return Err(bad("map merge final extent"));}
  if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE addressed map merge: adopted_shards={adopted_count} reused_compositions={reused_compositions} equal_leaf_pages={equal_leaf_pages} equal_leaf_rows={equal_leaf_rows} collision_rows={collision_rows} rows={merged_count}");}
  // Publish changed shard compositions in bounded batches. Each recipe owns
  // its exact output shard before becoming eligible; no carried source root is
  // marked merely because a composition references it.
  for pending in pending_receipts.chunks(32){
   let selector_stage=store.begin_producer_stage(None)?;let mut records=Vec::new();let mut dependencies=BTreeMap::new();let mut roots=Vec::new();
   for(id,name,destination,source)in pending{
    let descriptor=result.reader()?.root.shards[*id as usize].as_ref().ok_or_else(||bad("map composed shard missing"))?;
    let count=result.shard(*id)?.ok_or_else(||bad("map composed shard missing"))?.count;
    let receipt=MergeShardReceipt{version:1,partition:*id,destination:*destination,source:*source,count,result:descriptor.clone()};
    let mut bytes=BoundedBytes::new(64*1024);serde_json::to_writer(&mut bytes,&receipt).map_err(error)?;
    let key=descriptor.locator();roots.push(key.clone());dependencies.insert(receipts.locator_key(name),vec![key]);records.push((name.clone(),bytes.into_inner()));
   }
   let witnesses=store.witness_many(&roots,64*1024,None)?;
   if witnesses.len()!=roots.len()||witnesses.iter().any(|w|w.value_digest.is_none())||selector_stage.retain_named(&witnesses,None)?!=Commit::Applied{return Err(bad("map shard receipt retain conflict"));}
   if receipts.write_many_owned(&records,&dependencies,&selector_stage,None)?!=Commit::Applied{return Err(bad("map shard receipt publication conflict"));}
   // Each complete receipt now owns its exact result under the live stage.
   // Only actual Applied locator writes enter the shared writer frontier.
   selector_stage.mark_complete_packed_members(None)?;
  }
  // The selector stage owns only this result and its actual newly authored
  // packed records. Never assert eligibility for carried shard roots.
  let selector_stage=store.begin_producer_stage(None)?;
  let result_key=result.ownership_key().ok_or_else(||bad("map composition root missing"))?;
  let witnesses=store.witness_many(std::slice::from_ref(&result_key),4096,None)?;
  if witnesses.len()!=1||witnesses[0].value_digest.is_none()||selector_stage.retain_named(&witnesses,None)?!=Commit::Applied{return Err(bad("map composition ownership conflict"));}
  let receipt=MergeReceipt{version:1,destination:destination_identity,source:source_identity,result:result.address.clone().ok_or_else(||bad("map composition address missing"))?};
  let mut bytes=BoundedBytes::new(64*1024);serde_json::to_writer(&mut bytes,&receipt).map_err(error)?;
  let dependencies=BTreeMap::from([(receipts.locator_key(&name),vec![result_key.clone()])]);
  if receipts.write_many_owned(&[(name.clone(),bytes.into_inner())],&dependencies,&selector_stage,None)?!=Commit::Applied{return Err(bad("map composition publication conflict"));}
  let _selector_pin=receipts.pin(&name,None)?.ok_or_else(||bad("map composition selector missing"))?;
  // The accepted selector pin owns the complete receipt and result closure;
  // retained source roots never enter this stage's actual writer frontier.
  selector_stage.mark_complete_packed_members(None)?;
  // Only now release the previous destination. False/error never changes it.
  *self=result;drop(selector_stage);drop(stage);Ok(true)
 }
 fn mark_merge_root(&self,store:&Store)->io::Result<()>{
  let key=self.ownership_key().ok_or_else(||bad("map merge root authority"))?;
  let witnesses=store.witness_many(std::slice::from_ref(&key),4096,None)?;
  if witnesses.len()!=1||witnesses[0].value_digest.is_none()||store.mark_retirable_roots(&witnesses,None)?!=Commit::Applied{return Err(bad("map merge root eligibility conflict"));}Ok(())
 }
 fn publish_root_directory(store:&Store,outer:&ProducerStage,root:Root)->io::Result<(Self,Key)>{
  if root.version!=1||root.count>ROWS||root.shards.len()!=256{return Err(bad("map root publication shape"));}
  let results=QueryResults::new(store.clone(),NS)?;let count=root.count;
  let mut bytes=BoundedBytes::new(1024*1024);serde_json::to_writer(&mut bytes,&root).map_err(error)?;
  let payload=bytes.into_inner();let key=format!("root:{:x}",Sha256::digest(&payload));let dependencies=root.shards.iter().flatten().map(|d|d.locator()).collect();
  let d=results.publish_owned(&[QueryResultRecord{key,payload,dependencies}],outer,None)?.pop().ok_or_else(||bad("map root publish"))?;let locator=d.locator();
  let mut map=Self{overlay:Default::default(),address:Some(Address{version:1,count,root:d}),reader:None,len:count,overlay_bytes:0,identity_shards:Mutex::new([None;256])};
  map.bind(store)?;Ok((map,locator))
 }
 /// Returned map pins its complete root. Caller must add root to its accepted
 /// parent before releasing the supplied stage/marking its complete members.
 pub fn capture_owned(&self,store:&Store,outer:&ProducerStage)->io::Result<(Self,Key)>{self.capture_owned_with_dependencies(store,outer,&|_,_|Ok(Vec::new()))}
 /// The callback describes complete immutable producer children for actual
 /// owned values. Their previous root pin/fresh producer stage must stay alive
 /// until this captures the returned complete parent; no payload is inferred.
 /// Carried leaves/roots retain their existing closure without callback replay.
 /// Producers must use one stable ownership policy for their whole map family.
 pub fn capture_owned_with_dependencies<F>(&self,store:&Store,outer:&ProducerStage,dependencies:&F)->io::Result<(Self,Key)> where F:Fn(&str,&V)->io::Result<Vec<Key>>{if !outer.same_store(store){return Err(bad("map capture stage store mismatch"));}if self.len>ROWS||self.overlay_bytes>OVERLAY{return Err(bad("map row/overlay bound"));}if self.address.is_some()&&self.reader.is_none(){return Err(bad("capture unbound addressed map"));}// A live complete source root already owns every unchanged shard and leaf.
 // Transfer that exact root while its reader pin is live, without re-encoding
 // the directory or inferring ownership from an equal count or semantic hash.
 if self.overlay.is_empty(){if let (Some(address),Some(reader))=(&self.address,&self.reader){if reader.store.same_store(store){
  let root=address.root.locator();if reader.pin.root()!=&root{return Err(bad("map source root pin mismatch"));}
  let witnesses=store.witness_many(std::slice::from_ref(&root),4096,None)?;
  if witnesses.len()!=1||witnesses[0].value_digest.is_none()||outer.retain_named(&witnesses,None)?!=Commit::Applied{return Err(bad("map complete root carry conflict"));}
  return Ok((self.clone(),root));
 }}}
 let results=QueryResults::new(store.clone(),NS)?;let mut shards=Vec::with_capacity(256);let mut metadata=0usize;
 // Complete bound roots authenticate unchanged shard dependencies. Transfer
 // their ownership in bounded windows rather than one storage transaction per
 // partition; changed shards still use their own producer handoff below.
 if let Some(reader)=&self.reader{
  let carried:Vec<_>=reader.root.shards.iter().enumerate().filter(|(id,_)|self.overlay.partition(*id as u8).is_empty()).filter_map(|(_,descriptor)|descriptor.as_ref().map(QueryResultDescriptor::locator)).collect();
  for keys in carried.chunks(64){
   let retain=|witnesses:Vec<ReadWitness>,count:usize|->io::Result<()>{if witnesses.len()!=count||witnesses.iter().any(|w|w.value_digest.is_none())||outer.retain_named(&witnesses,None)?!=Commit::Applied{return Err(bad("map carry conflict"));}Ok(())};
   retain(store.witness_many(keys,64*1024,None)?,keys.len())?;
  }
 }
 let mut cohort:Option<ProducerStage>=None;let mut cohort_roots=Vec::<Key>::with_capacity(32);
 let finish_cohort=|cohort:&mut Option<ProducerStage>,roots:&mut Vec<Key>|->io::Result<()>{
  let Some(local)=cohort.as_ref()else{return Ok(());};
  if !roots.is_empty(){let witnesses=store.witness_many(roots,128*1024,None)?;if witnesses.len()!=roots.len()||witnesses.iter().any(|row|row.value_digest.is_none())||outer.retain_named(&witnesses,None)?!=Commit::Applied{return Err(bad("map shard cohort handoff"));}}
  // The receiving parent owns all accepted shard roots before this writer's
  // eligibility or release, including a partially authored capacity retry.
  local.mark_complete_packed_members(None)?;
  if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE addressed map shard cohort: shards={} members={} retained_bytes={}",roots.len(),local.owned_member_count(),local.retained_bytes());}
  cohort.take();roots.clear();Ok(())
 };
 for id in 0..256u16{if self.overlay.partition(id as u8).is_empty(){shards.push(self.reader.as_ref().and_then(|reader|reader.root.shards[id as usize].clone()));continue;}
 if cohort_roots.len()>=32||cohort.as_ref().is_some_and(|local|local.owned_member_count()>=4096||local.retained_bytes()>=4*1024*1024){finish_cohort(&mut cohort,&mut cohort_roots)?;}
 if cohort.is_none(){cohort=Some(store.begin_producer_stage(None)?);}
 let prior_metadata=metadata;
 let capture_partition=|local:&ProducerStage,metadata:&mut usize|->io::Result<Option<QueryResultDescriptor>>{
 let _capture_metadata=self.reader.as_ref().map(|reader|reader.directory_account.reserve(META+2*1024*1024+PAGE));
 let mut pages=Vec::new();let mut rows=Vec::<(String,V)>::new();let mut bytes=0usize;let mut total=0usize;let mut pending=Vec::new();let mut pending_bytes=0usize;let mut row_dependencies=BTreeSet::<Key>::new();let mut dependency_bytes=0usize;let mut external=BTreeSet::<Key>::new();let mut external_bytes=0usize;let mut flush=|rows:&mut Vec<(String,V)>,pages:&mut Vec<PageRef>,row_dependencies:&mut BTreeSet<Key>,dependency_bytes:&mut usize|->io::Result<()>{if rows.is_empty(){return Ok(())}let mut encoded=BoundedBytes::new(PAGE);serde_json::to_writer(&mut encoded,&*rows).map_err(error)?;let payload=encoded.into_inner();let first=rows.first().unwrap().0.clone();let last=rows.last().unwrap().0.clone();let count=rows.len();let key=format!("leaf:{:x}",Sha256::digest(&payload));let children:Vec<_>=row_dependencies.iter().cloned().collect();for group in children.chunks(64){let witnessed=store.witness_many(group,1024*1024,None)?;if witnessed.iter().any(|row|row.value_digest.is_none())||local.retain_named(&witnessed,None)?!=Commit::Applied{return Err(bad("map value dependency ownership conflict"));}}for child in &children{if !external.contains(child){let charge=child.namespace.capacity()+child.name.capacity()+128;if external_bytes.saturating_add(charge)>2*1024*1024{return Err(std::io::Error::new(std::io::ErrorKind::Unsupported,"map external dependency metadata bound"));}external_bytes+=charge;external.insert(child.clone());}}let record=QueryResultRecord{key,payload,dependencies:children};let result=results.planned_descriptor(&record)?;pending_bytes+=record.payload.len()+512+record.dependencies.iter().map(|key|key.namespace.capacity()+key.name.capacity()+128).sum::<usize>();pending.push(record);if pending_bytes>=2*1024*1024||pending.len()>=4{results.publish_owned(&pending,&local,None)?;pending.clear();pending_bytes=0;}if pages.len()>=1023{return Err(bad("map shard page bound"));}let max_key_bytes=rows.iter().map(|row|row.0.len()).max().unwrap_or(0);pages.push(PageRef{first,last,count,result,max_key_bytes});rows.clear();row_dependencies.clear();*dependency_bytes=0;Ok(())};
 // Physical page boundaries are transport only; logical ordered rows remain exact.
 // Reserve worst-case escaped boundary metadata before choosing sparse capture.
 let base=self.shard(id as u8)?;let overlay=self.overlay.partition(id as u8);
 // A source-issued key extent bounds new split boundaries without leaf demand.
 let sparse=self.reader.as_ref().is_some_and(|reader|reader.store.same_store(store)) && base.as_ref().is_some_and(|base|{
  let max_key=base.pages.iter().map(|page|page.max_key_bytes).chain(overlay.keys().map(String::len)).max().unwrap_or(0);
  let maximum_pages=base.pages.len().saturating_add(overlay.len().saturating_mul(2));
  maximum_pages<=1023 && maximum_pages.saturating_mul(max_key.saturating_mul(12).saturating_add(2048)).saturating_add(256)<=(1024*1024).min(META.saturating_sub(*metadata))
 });
 let mut carried=BTreeSet::new();
 macro_rules! emit {($key:expr,$value:expr)=>{{let key:&str=$key;let value:&V=$value;let mut measure=BoundedBytes::new(PAGE/2);serde_json::to_writer(&mut measure,&(key,value)).map_err(error)?;let charge=measure.into_inner().len()+2;let mut children=dependencies(key,value)?;children.sort();children.dedup();let child_bytes=children.iter().map(|child|child.namespace.len()+child.name.len()+128).sum::<usize>();if children.len()>1023||child_bytes>2*1024*1024{return Err(std::io::Error::new(std::io::ErrorKind::Unsupported,"map value dependency bound"));}if !rows.is_empty()&&(bytes+charge>PAGE-16||rows.len()>=4096||row_dependencies.len()+children.len()>1023||dependency_bytes.saturating_add(child_bytes)>2*1024*1024){flush(&mut rows,&mut pages,&mut row_dependencies,&mut dependency_bytes)?;bytes=0;}for child in children{let retained=child.namespace.capacity()+child.name.capacity()+128;if row_dependencies.insert(child){dependency_bytes=dependency_bytes.saturating_add(retained);}}if dependency_bytes>2*1024*1024{return Err(std::io::Error::new(std::io::ErrorKind::Unsupported,"map dependency metadata bound"));}bytes+=charge;rows.push((key.to_owned(),value.clone()));total+=1;}}}
 if sparse{
  let mut additions=overlay.iter().peekable();
  for page in &base.as_ref().unwrap().pages{
   while additions.peek().is_some_and(|(key,_)|key.as_str()<page.first.as_str()){let(key,value)=additions.next().unwrap();if let Some(value)=value{emit!(key,value);}}
   if !additions.peek().is_some_and(|(key,_)|key.as_str()<=page.last.as_str()){
    flush(&mut rows,&mut pages,&mut row_dependencies,&mut dependency_bytes)?;bytes=0;total+=page.count;pages.push(page.clone());carried.insert(page.result.locator());
   }else{
    for(key,value)in self.leaf(id as u8,page)?.iter(){
     while additions.peek().is_some_and(|(next,_)|next.as_str()<key.as_str()){let(next,value)=additions.next().unwrap();if let Some(value)=value{emit!(next,value);}}
     if additions.peek().is_some_and(|(next,_)|next.as_str()==key.as_str()){let(next,value)=additions.next().unwrap();if let Some(value)=value{emit!(next,value);}}else{emit!(key,value);}
    }
    flush(&mut rows,&mut pages,&mut row_dependencies,&mut dependency_bytes)?;bytes=0;
   }
  }
  for(key,value)in additions{if let Some(value)=value{emit!(key,value);}}
  let keys:Vec<_>=carried.iter().cloned().collect();
  for group in keys.chunks(64){let witnesses=store.witness_many(group,64*1024,None)?;if witnesses.len()!=group.len()||witnesses.iter().any(|w|w.value_digest.is_none())||local.retain_named(&witnesses,None)?!=Commit::Applied{return Err(bad("map leaf carry conflict"));}}
 }else{self.visit_shard(id as u8,&mut|key,value|{emit!(key,value);Ok(())})?;}
 flush(&mut rows,&mut pages,&mut row_dependencies,&mut dependency_bytes)?;if pages.is_empty(){return Ok(None);}let dependencies=pages.iter().map(|p|p.result.locator()).collect();let shard=Shard{count:total,pages};let mut encoded=BoundedBytes::new(1024*1024);serde_json::to_writer(&mut encoded,&shard).map_err(error)?;let payload=encoded.into_inner();*metadata=metadata.saturating_add(payload.len());if *metadata>META{return Err(bad("map directory metadata bound"));}let key=format!("shard:{:x}",Sha256::digest(&payload));pending.push(QueryResultRecord{key,payload,dependencies});let d=results.publish_owned(&pending,&local,None)?.pop().ok_or_else(||bad("map shard publish"))?;Ok(Some(d))
 };
 let result=capture_partition(cohort.as_ref().expect("map cohort initialized"),&mut metadata);
 let descriptor=match result{
  Err(error)if ProducerStage::is_capacity_error(&error)&&!cohort_roots.is_empty()=>{
   finish_cohort(&mut cohort,&mut cohort_roots)?;cohort=Some(store.begin_producer_stage(None)?);
   // A failed partition has no admitted parent descriptor. Its directory
   // allowance is accounted only once by the successful retry.
   metadata=prior_metadata;
   capture_partition(cohort.as_ref().expect("map retry cohort initialized"),&mut metadata)?
  },
  other=>other?,
 };
 if let Some(descriptor)=&descriptor{cohort_roots.push(descriptor.locator());}shards.push(descriptor);
 }
 finish_cohort(&mut cohort,&mut cohort_roots)?;
 Self::publish_root_directory(store,outer,Root{version:1,count:self.len,shards})}
}
/// A constant-residency serialization sink; reject oversized values during
/// hashing, before a buffer could be allocated. No partial digest is cached.
struct IdentityWriter<'a>{hash:&'a mut Sha256,bytes:u64}
impl io::Write for IdentityWriter<'_>{
 fn write(&mut self,bytes:&[u8])->io::Result<usize>{let next=self.bytes.checked_add(bytes.len()as u64).filter(|size|*size<=OVERLAY as u64).ok_or_else(||bad("map identity value extent"))?;self.hash.update(bytes);self.bytes=next;Ok(bytes.len())}
 fn flush(&mut self)->io::Result<()>{Ok(())}
}
impl<V:Clone+Serialize> Serialize for AddressedMap<V>{
 fn serialize<S:serde::Serializer>(&self,s:S)->Result<S::Ok,S::Error>{
  use serde::ser::SerializeMap;
  let address=self.address.as_ref().ok_or_else(||serde::ser::Error::custom("capture addressed map before serialization"))?;
  if !self.overlay.is_empty(){return Err(serde::ser::Error::custom("capture modified addressed map before serialization"));}
  let mut map=s.serialize_map(Some(1))?;map.serialize_entry(TAG,address)?;map.end()
 }
}
impl<'de,V:AddressedValue> Deserialize<'de> for AddressedMap<V>{
 fn deserialize<D:serde::Deserializer<'de>>(d:D)->Result<Self,D::Error>{
  struct Map<V>(PhantomData<V>);
  impl<'de,V:AddressedValue> Visitor<'de> for Map<V>{
   type Value=AddressedMap<V>;
   fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"current addressed map descriptor")}
   fn visit_map<A:MapAccess<'de>>(self,mut map:A)->Result<Self::Value,A::Error>{
    if map.next_key::<String>()?.as_deref()!=Some(TAG){return Err(serde::de::Error::custom("addressed map descriptor required"));}
    let address:Address=map.next_value()?;
    if address.version!=1||address.count>ROWS{return Err(serde::de::Error::custom("map descriptor shape"));}
    if map.next_key::<String>()?.is_some(){return Err(serde::de::Error::custom("map descriptor trailing rows"));}
    let mut result=AddressedMap::default();result.len=address.count;result.address=Some(address);Ok(result)
   }
  }
  d.deserialize_map(Map(PhantomData))
 }
}
