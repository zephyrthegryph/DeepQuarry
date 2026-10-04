//! Prepared segment layout facts share the same transactional result graph.
use super::*;
use dm_store::{Change,Commit,Key,ProducerStage,QueryResultDescriptor,QueryResultRecord,QueryResults};
const LAYOUTS:&str="prepared-segment-layouts-v1";
const PAGES:&str="prepared-segment-layout-pages-v1";
const LIMIT:usize=1024*1024;
#[derive(Serialize,Deserialize)]
struct Layout{digest:[u8;32],len:usize,#[serde(deserialize_with="indices")]lines:Vec<usize>,#[serde(deserialize_with="indices")]utf8:Vec<usize>}
fn indices<'de,D:serde::Deserializer<'de>>(decoder:D)->Result<Vec<usize>,D::Error>{
 struct Visitor;
 impl<'de> serde::de::Visitor<'de> for Visitor{
  type Value=Vec<usize>;
  fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{f.write_str("bounded layout offsets")}
  fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut rows:A)->Result<Self::Value,A::Error>{let mut values=Vec::new();while let Some(value)=rows.next_element()?{if values.len()==(LIMIT-512)/8{return Err(serde::de::Error::custom("layout offset count bound"));}values.push(value);}Ok(values)}
 }decoder.deserialize_seq(Visitor)
}
fn input(digest:&[u8;32],len:usize)->String{format!("{}:{len}",digest.iter().map(|v|format!("{v:02x}")).collect::<String>())}
#[derive(Clone,Serialize,Deserialize)]
pub(super) struct Handle{descriptor:QueryResultDescriptor,bytes:usize,#[serde(default)]line_count:Option<usize>}
impl Handle{pub(super) fn retained_bytes(&self)->usize{let key=self.descriptor.locator();self.descriptor.key().len()+key.namespace.len()+key.name.len()+256}}
/// A page receipt is valid only under its inventory's live parent pin and Store.
#[derive(Clone)]
pub(super) struct PageReceipt{identity:[u8;32],root:Key}
impl PageReceipt{pub(super) fn retained_bytes(&self)->usize{self.root.namespace.capacity()+self.root.name.capacity()+96}}
fn page_identity(rows:&[Option<Handle>])->[u8;32]{
 let mut hash=Sha256::new();hash.update(b"prepared-layout-page-receipt-v1");hash.update((rows.len()as u64).to_le_bytes());
 for row in rows{match row{None=>hash.update([0]),Some(row)=>{
  hash.update([1]);let key=row.descriptor.locator();
  for text in [&key.namespace,&key.name]{hash.update((text.len()as u64).to_le_bytes());hash.update(text.as_bytes());}
  hash.update(row.descriptor.digest().as_bytes());hash.update((row.bytes as u64).to_le_bytes());if let Some(count)=row.line_count{hash.update(b"line-count");hash.update((count as u64).to_le_bytes());}
 }}}
 hash.finalize().into()
}
pub(super) struct Publication{
 pub pages:Vec<Key>,pub page_receipts:Vec<PageReceipt>,pub carried_pages:Vec<dm_store::ReadWitness>,pub layouts:BTreeMap<[u8;32],Handle>,
 pub inline_lines:Vec<Vec<usize>>,pub inline_utf8:Vec<Vec<usize>>,pub stage:ProducerStage,
}
pub(super) fn publish(store:&dm_store::Store,pieces:&[Arc<ExpandedSegment>],previous:Option<&SourceInventory>)->io::Result<Publication>{
 let mut reused_count=0usize;let mut authored_count=0usize;
 let query=QueryResults::new(store.clone(),LAYOUTS)?;let stage=store.begin_producer_stage(None)?;
 let mut result=Publication{pages:Vec::new(),page_receipts:Vec::new(),carried_pages:Vec::new(),layouts:BTreeMap::new(),inline_lines:Vec::with_capacity(pieces.len()),inline_utf8:Vec::with_capacity(pieces.len()),stage};
 if pieces.len()>16384{
  for piece in pieces{let layout=piece.layout_arrays()?;result.inline_lines.push(layout.lines().to_vec());result.inline_utf8.push(layout.non_boundaries().to_vec());}
  if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE prepared layout inline fallback: segments={}",pieces.len());}return Ok(result);
 }
 for (page_index,group) in pieces.chunks(128).enumerate(){
  let local=store.begin_producer_stage(None)?;let mut descriptors:Vec<Option<Handle>>=Vec::with_capacity(group.len());
  let mut pending:Vec<QueryResultRecord>=Vec::new();let mut positions:Vec<Vec<usize>>=Vec::new();let mut reused=Vec::new();
  let flush=|pending:&mut Vec<QueryResultRecord>,positions:&mut Vec<Vec<usize>>,descriptors:&mut Vec<Option<Handle>>|->io::Result<()>{
   if pending.is_empty(){return Ok(());}
   let sizes=pending.iter().map(|v|v.payload.len()).collect::<Vec<_>>();let published=query.publish_owned(pending,&local,None)?;
   for((indices,descriptor),bytes)in positions.drain(..).zip(published).zip(sizes){for position in indices{descriptors[position]=Some(Handle{descriptor:descriptor.clone(),bytes,line_count:Some(group[position].layout.as_ref().map_or(group[position].lines.len(),|v|v.line_count()))});}}
   pending.clear();Ok(())
  };
  for piece in group{
   let position=descriptors.len();descriptors.push(None);
   let prior=result.layouts.get(&piece.digest).or_else(||previous.filter(|v|v.layout_pin.is_some()&&v.layout_database.as_deref()==Some(store.database_path())).and_then(|v|v.layouts.get(&piece.digest)));
   if let Some(prior)=prior.filter(|v|v.descriptor.key()==input(&piece.digest,piece.content_len)&&v.bytes>0&&v.bytes<=LIMIT){
    reused_count+=1;query.validate_descriptor(&prior.descriptor)?;reused.push(prior.descriptor.locator());descriptors[position]=Some(prior.clone());
   }else if piece.content_len<=512*1024{
    let offsets=piece.layout_arrays()?;let piece_lines=offsets.lines();let piece_utf8=offsets.non_boundaries();if (piece_lines.len()+piece_utf8.len()).saturating_mul(8).saturating_add(512)>LIMIT{continue;}
    #[derive(Serialize)]
    struct BorrowedLayout<'a>{digest:[u8;32],len:usize,lines:&'a[usize],utf8:&'a[usize]}
    struct LayoutWriter{bytes:dm_store::BoundedBytes,exceeded:bool}
    impl io::Write for LayoutWriter{
     fn write(&mut self,bytes:&[u8])->io::Result<usize>{if bytes.len()>self.bytes.limit().saturating_sub(self.bytes.len()){self.exceeded=true;}io::Write::write(&mut self.bytes,bytes)}
     fn flush(&mut self)->io::Result<()>{io::Write::flush(&mut self.bytes)}
    }
    let layout=BorrowedLayout{digest:piece.digest,len:piece.content_len,lines:piece_lines,utf8:piece_utf8};
    let mut encoded=LayoutWriter{bytes:dm_store::BoundedBytes::new(LIMIT),exceeded:false};
    if let Err(error)=layout.serialize(&mut rmp_serde::Serializer::new(&mut encoded)){if encoded.exceeded{continue;}return Err(io::Error::other(error));}
    let bytes=encoded.bytes.into_inner();
    let key=input(&piece.digest,piece.content_len);if let Some(index)=pending.iter().position(|v|v.key==key){positions[index].push(position);}else{authored_count+=1;pending.push(QueryResultRecord{key,payload:bytes,dependencies:Vec::new()});positions.push(vec![position]);}
    if pending.len()==128||pending.iter().map(|v|v.payload.len()+v.key.len()+256).sum::<usize>()>6*1024*1024{flush(&mut pending,&mut positions,&mut descriptors)?;}
   }
  }
  flush(&mut pending,&mut positions,&mut descriptors)?;
  let carried=if reused.is_empty(){Vec::new()}else{reused.sort();reused.dedup();let witnesses=store.witness_many(&reused,1024*1024,None)?;if !matches!(local.retain_named(&witnesses,None)?,Commit::Applied){return Err(io::Error::other("prepared layout retention conflict"));}witnesses};
  let identity=page_identity(&descriptors);
  let prior=previous.filter(|v|v.layout_pin.is_some()&&v.layout_database.as_deref()==Some(store.database_path()))
   .and_then(|v|v.layout_page_receipts.get(page_index)).filter(|v|v.identity==identity);
  let carried_page=prior.is_some();
  let page=if let Some(prior)=prior{
   // The accepted parent owns this exact ordered descriptor page. Retain its
   // root before releasing the old parent; no unchanged page payload is encoded.
   prior.root.clone()
  }else{
   let children=descriptors.iter().flatten().map(|v|v.descriptor.locator()).collect::<Vec<_>>();
   let mut bytes=dm_store::BoundedBytes::new(LIMIT);serde_json::to_writer(&mut bytes,&descriptors).map_err(io::Error::other)?;let bytes=bytes.into_inner();
   let page=Key::new(PAGES,format!("{:x}",Sha256::digest(&bytes)));
   if !matches!(local.write_named_owned(&[Change::Put(page.clone(),bytes)],&BTreeMap::from([(page.clone(),children)]),None)?,Commit::Applied){return Err(io::Error::other("prepared layout page publication conflict"));}
   page
  };
  let witnesses=store.witness_many(std::slice::from_ref(&page),64*1024,None)?;
  if witnesses[0].value_digest.is_none(){return Err(io::Error::other("prepared layout accepted page missing"));}
  if !matches!(result.stage.retain_named(&witnesses,None)?,Commit::Applied){return Err(io::Error::other("prepared layout page handoff conflict"));}
  // The new parent stage owns the complete page closure before retiring
  // actual successful writes. Explicit carried descriptor retirement preserves
  // this producer's prior policy without re-enumerating stage membership.
  local.mark_complete_packed_members(None)?;
  if !carried.is_empty()&&!matches!(store.mark_retirable_roots(&carried,None)?,Commit::Applied){return Err(io::Error::other("prepared carried layout eligibility conflict"));}
  if carried_page{result.carried_pages.extend(witnesses);}
  result.page_receipts.push(PageReceipt{identity,root:page.clone()});result.pages.push(page);
  for(piece,descriptor)in group.iter().zip(descriptors){
   if let Some(descriptor)=descriptor{result.layouts.insert(piece.digest,descriptor);result.inline_lines.push(Vec::new());result.inline_utf8.push(Vec::new());}
   else{let layout=piece.layout_arrays()?;result.inline_lines.push(layout.lines().to_vec());result.inline_utf8.push(layout.non_boundaries().to_vec());}
  }
 }
 if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE prepared layout publication: pages={} authored={} reused={} inline={}",result.pages.len(),authored_count,reused_count,result.inline_lines.iter().zip(&result.inline_utf8).filter(|(a,b)|!a.is_empty()||!b.is_empty()).count());}
 Ok(result)
}
const DECODE_WORKSPACE:usize=6*LIMIT;
#[derive(Default)]
struct LayoutWorkspace{account:Arc<dm_work::retained_memory::AllocationAccount>,cache:std::sync::Mutex<BTreeMap<Key,Arc<DecodedLayout>>>}
struct DecodedLayout{layout:Layout,encoded_len:usize,_charge:dm_work::retained_memory::AllocationReservation}
impl dm_syntax::LayoutOffsets for DecodedLayout{fn lines(&self)->&[usize]{&self.layout.lines}fn non_boundaries(&self)->&[usize]{&self.layout.utf8}}
struct AddressedLayout{workspace:Arc<LayoutWorkspace>,store:dm_store::Store,handle:Handle,digest:[u8;32],len:usize,_pin:dm_store::RootPin}
impl std::fmt::Debug for AddressedLayout{fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{f.debug_struct("AddressedLayout").field("len",&self.len).finish()}}
impl dm_syntax::SegmentLayout for AddressedLayout{
 fn line_count(&self)->usize{self.handle.line_count.expect("complete layout count")}
 fn resident_bytes(&self)->usize{self.handle.retained_bytes()+self._pin.retained_bytes()+std::mem::size_of::<Self>()+128}
 // Frozen generation admission conservatively charges the complete window;
 // the separate live account enforces actual cache and escaped-lease bytes.
 fn shared_workspace(&self)->Option<(usize,usize)>{Some((Arc::as_ptr(&self.workspace.account) as usize,DECODE_WORKSPACE+128))}
 fn read(&self)->Result<Arc<dyn dm_syntax::LayoutOffsets>,String>{
  let key=self.handle.descriptor.locator();let mut cache=self.workspace.cache.lock().unwrap_or_else(|e|e.into_inner());
  if let Some(value)=cache.get(&key){if value.encoded_len!=self.handle.bytes||value.layout.digest!=self.digest||value.layout.len!=self.len||value.layout.lines.len()!=self.line_count(){return Err("prepared layout cached descriptor mismatch".into());}return Ok(value.clone());}
  // Reserve the bounded raw transport and both offset Vec capacities before
  // reading/decoding. Escaped leases keep this account charged after eviction.
  let scratch=3*LIMIT+4096;
  if self.workspace.account.live_bytes().saturating_add(scratch)>DECODE_WORKSPACE{cache.clear();}
  if self.workspace.account.live_bytes().saturating_add(scratch)>DECODE_WORKSPACE{return Err("prepared layout workspace pressure".into());}
  let mut charge=self.workspace.account.reserve(scratch);
  let query=QueryResults::new(self.store.clone(),LAYOUTS).map_err(|e|e.to_string())?;
  let mut values=query.read_many(std::slice::from_ref(&self.handle.descriptor),LIMIT,LIMIT,None).map_err(|e|e.to_string())?;
  let bytes=values.pop().flatten().ok_or("prepared layout missing")?;
  if bytes.len()!=self.handle.bytes{return Err("prepared layout extent".into());}
  let layout:Layout=rmp_serde::from_slice(&bytes).map_err(|e|e.to_string())?;
  if layout.digest!=self.digest||layout.len!=self.len||layout.lines.len()!=self.line_count()
   ||(layout.lines.len()+layout.utf8.len()).saturating_mul(8).saturating_add(512)>LIMIT
   ||layout.lines.iter().any(|at|*at==0||*at>self.len)||layout.lines.windows(2).any(|v|v[0]>=v[1])
   ||layout.utf8.iter().any(|at|*at>=self.len)||layout.utf8.windows(2).any(|v|v[0]>=v[1]){return Err("prepared layout input/offset mismatch".into());}
  let retained=(layout.lines.capacity()+layout.utf8.capacity())*std::mem::size_of::<usize>()+std::mem::size_of::<DecodedLayout>()+key.namespace.capacity()+key.name.capacity()+256;
  let encoded_len=bytes.len();drop(bytes);charge.resize(retained);
  let value=Arc::new(DecodedLayout{layout,encoded_len,_charge:charge});cache.insert(key,value.clone());Ok(value)
 }
}
pub(super) fn restore(store:&dm_store::Store,pages:&[Key],pack:&[(String,usize)],lines:&mut[Vec<usize>],utf8:&mut[Vec<usize>],pin:&dm_store::RootPin)->io::Result<(BTreeMap<[u8;32],Handle>,Vec<PageReceipt>,Vec<Option<Arc<dyn dm_syntax::SegmentLayout>>>)>{
 if pages.len()!=pack.len().div_ceil(128)||pages.len()>128{return Err(io::Error::other("prepared layout page count"));}
 let query=QueryResults::new(store.clone(),LAYOUTS)?;let mut inventory=BTreeMap::new();let mut receipts=Vec::with_capacity(pages.len());let mut providers:Vec<Option<Arc<dyn dm_syntax::SegmentLayout>>>=vec![None;pack.len()];let workspace=Arc::new(LayoutWorkspace::default());
 for(page_index,page)in pages.iter().enumerate(){
  if page.namespace!=PAGES||page.name.len()!=64{return Err(io::Error::other("prepared layout page identity"));}
  let batch=store.read_many_bounded(std::slice::from_ref(page),LIMIT,LIMIT,None)?;
  let bytes=batch.values[0].as_ref().ok_or_else(||io::Error::other("prepared layout page missing"))?;
  if format!("{:x}",Sha256::digest(bytes))!=page.name{return Err(io::Error::other("prepared layout page digest"));}
  let descriptors=serde_json::from_slice::<BoundedPage>(bytes).map_err(io::Error::other)?.0;
  receipts.push(PageReceipt{identity:page_identity(&descriptors),root:page.clone()});
  let start=page_index*128;let end=(start+128).min(pack.len());
  if descriptors.len()!=end-start{return Err(io::Error::other("prepared layout page coverage"));}
  let mut requested=Vec::new();
  for (index,value) in descriptors.into_iter().enumerate(){if let Some(handle)=value{
   let ordinal=start+index;query.validate_descriptor(&handle.descriptor)?;let(digest,len)=&pack[ordinal];
   if digest.len()!=64||handle.descriptor.key()!=format!("{digest}:{len}")||handle.bytes==0||handle.bytes>LIMIT{return Err(io::Error::other("prepared layout descriptor input"));}
   if let Some(count)=handle.line_count{
    if count>(LIMIT-512)/8||count>*len{return Err(io::Error::other("prepared layout count"));}
    let mut identity=[0u8;32];for(at,byte)in identity.iter_mut().enumerate(){*byte=u8::from_str_radix(&digest[at*2..at*2+2],16).map_err(io::Error::other)?;}
    inventory.insert(identity,handle.clone());providers[ordinal]=Some(Arc::new(AddressedLayout{workspace:workspace.clone(),store:store.clone(),handle,digest:identity,len:*len,_pin:pin.clone()}));
   }else{requested.push((ordinal,handle));}
  }}
  let mut cursor=0;
  while cursor<requested.len(){
   let mut end=cursor;let mut budget=0usize;
   while end<requested.len(){let size=requested[end].1.bytes;if size==0||size>LIMIT{return Err(io::Error::other("prepared layout extent bound"));}if end>cursor&&budget+size>6*LIMIT{break;}budget+=size;end+=1;}
   let group=&requested[cursor..end];let addressed=group.iter().map(|(_,v)|v.descriptor.clone()).collect::<Vec<_>>();
   let values=query.read_many(&addressed,LIMIT,6*LIMIT,None)?;
   for((ordinal,handle),bytes)in group.iter().zip(values){
    let bytes=bytes.ok_or_else(||io::Error::other("prepared layout result missing"))?;
    if bytes.len()!=handle.bytes{return Err(io::Error::other("prepared layout encoded extent"));}
    let layout:Layout=rmp_serde::from_slice(&bytes).map_err(io::Error::other)?;
    if (layout.lines.len()+layout.utf8.len()).saturating_mul(8).saturating_add(512)>LIMIT||handle.descriptor.key()!=input(&layout.digest,layout.len)||pack[*ordinal].0!=layout.digest.iter().map(|v|format!("{v:02x}")).collect::<String>()||layout.len!=pack[*ordinal].1{return Err(io::Error::other("prepared layout input mismatch"));}
    lines[*ordinal]=layout.lines;utf8[*ordinal]=layout.utf8;inventory.insert(layout.digest,handle.clone());
   }cursor=end;
  }
 }
 Ok((inventory,receipts,providers))
}
struct BoundedPage(Vec<Option<Handle>>);
impl<'de> Deserialize<'de> for BoundedPage{
 fn deserialize<D:serde::Deserializer<'de>>(decoder:D)->Result<Self,D::Error>{
  struct Visitor;
  impl<'de> serde::de::Visitor<'de> for Visitor{
   type Value=BoundedPage;
   fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{f.write_str("at most128 layout slots")}
   fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut rows:A)->Result<Self::Value,A::Error>{let mut values=Vec::new();while let Some(value)=rows.next_element()?{if values.len()==128{return Err(serde::de::Error::custom("layout slot bound"));}values.push(value);}Ok(BoundedPage(values))}
  }decoder.deserialize_seq(Visitor)
 }
}
