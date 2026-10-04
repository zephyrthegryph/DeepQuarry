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
pub(super) struct Handle{descriptor:QueryResultDescriptor,bytes:usize}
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
  hash.update(row.descriptor.digest().as_bytes());hash.update((row.bytes as u64).to_le_bytes());
 }}}
 hash.finalize().into()
}
pub(super) struct Publication{
 pub pages:Vec<Key>,pub page_receipts:Vec<PageReceipt>,pub layouts:BTreeMap<[u8;32],Handle>,
 pub inline_lines:Vec<Vec<usize>>,pub inline_utf8:Vec<Vec<usize>>,pub stage:ProducerStage,
}
pub(super) fn publish(store:&dm_store::Store,pieces:&[Arc<ExpandedSegment>],previous:Option<&SourceInventory>)->io::Result<Publication>{
 let mut reused_count=0usize;let mut authored_count=0usize;
 let query=QueryResults::new(store.clone(),LAYOUTS)?;let stage=store.begin_producer_stage(None)?;
 let mut result=Publication{pages:Vec::new(),page_receipts:Vec::new(),layouts:BTreeMap::new(),inline_lines:Vec::with_capacity(pieces.len()),inline_utf8:Vec::with_capacity(pieces.len()),stage};
 if pieces.len()>16384{
  result.inline_lines=pieces.iter().map(|v|v.lines.to_vec()).collect();result.inline_utf8=pieces.iter().map(|v|v.non_boundaries.to_vec()).collect();
  if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE prepared layout inline fallback: segments={}",pieces.len());}return Ok(result);
 }
 for (page_index,group) in pieces.chunks(128).enumerate(){
  let local=store.begin_producer_stage(None)?;let mut descriptors:Vec<Option<Handle>>=Vec::with_capacity(group.len());
  let mut pending:Vec<QueryResultRecord>=Vec::new();let mut positions:Vec<Vec<usize>>=Vec::new();let mut reused=Vec::new();
  let flush=|pending:&mut Vec<QueryResultRecord>,positions:&mut Vec<Vec<usize>>,descriptors:&mut Vec<Option<Handle>>|->io::Result<()>{
   if pending.is_empty(){return Ok(());}
   let sizes=pending.iter().map(|v|v.payload.len()).collect::<Vec<_>>();let published=query.publish_owned(pending,&local,None)?;
   for((indices,descriptor),bytes)in positions.drain(..).zip(published).zip(sizes){for position in indices{descriptors[position]=Some(Handle{descriptor:descriptor.clone(),bytes});}}
   pending.clear();Ok(())
  };
  for piece in group{
   let position=descriptors.len();descriptors.push(None);
   let prior=result.layouts.get(&piece.digest).or_else(||previous.filter(|v|v.layout_pin.is_some()&&v.layout_database.as_deref()==Some(store.database_path())).and_then(|v|v.layouts.get(&piece.digest)));
   if let Some(prior)=prior.filter(|v|v.descriptor.key()==input(&piece.digest,piece.content_len)&&v.bytes>0&&v.bytes<=LIMIT){
    reused_count+=1;query.validate_descriptor(&prior.descriptor)?;reused.push(prior.descriptor.locator());descriptors[position]=Some(prior.clone());
   }else if piece.content_len<=512*1024&&(piece.lines.len()+piece.non_boundaries.len()).saturating_mul(8).saturating_add(512)<=LIMIT{
    let layout=Layout{digest:piece.digest,len:piece.content_len,lines:piece.lines.to_vec(),utf8:piece.non_boundaries.to_vec()};
    let bytes=rmp_serde::to_vec(&layout).map_err(io::Error::other)?;
    if bytes.len()>LIMIT{return Err(io::Error::other("prepared layout payload bound"));}
    let key=input(&piece.digest,piece.content_len);if let Some(index)=pending.iter().position(|v|v.key==key){positions[index].push(position);}else{authored_count+=1;pending.push(QueryResultRecord{key,payload:bytes,dependencies:Vec::new()});positions.push(vec![position]);}
    if pending.len()==128||pending.iter().map(|v|v.payload.len()+v.key.len()+256).sum::<usize>()>6*1024*1024{flush(&mut pending,&mut positions,&mut descriptors)?;}
   }
  }
  flush(&mut pending,&mut positions,&mut descriptors)?;
  if !reused.is_empty(){reused.sort();reused.dedup();let witnesses=store.witness_many(&reused,1024*1024,None)?;if !matches!(local.retain_named(&witnesses,None)?,Commit::Applied){return Err(io::Error::other("prepared layout retention conflict"));}}
  let identity=page_identity(&descriptors);
  let prior=previous.filter(|v|v.layout_pin.is_some()&&v.layout_database.as_deref()==Some(store.database_path()))
   .and_then(|v|v.layout_page_receipts.get(page_index)).filter(|v|v.identity==identity);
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
  // Eligibility covers exact members staged by this layout producer, including
  // authenticated carried descriptors. Carried pages remain owned by their
  // accepted parent and the new staging lease.
  let complete=store.witness_many(&local.members(),2*1024*1024,None)?;if !matches!(store.mark_retirable_roots(&complete,None)?,Commit::Applied){return Err(io::Error::other("prepared layout eligibility conflict"));}
  result.page_receipts.push(PageReceipt{identity,root:page.clone()});result.pages.push(page);
  for(piece,descriptor)in group.iter().zip(descriptors){
   if let Some(descriptor)=descriptor{result.layouts.insert(piece.digest,descriptor);result.inline_lines.push(Vec::new());result.inline_utf8.push(Vec::new());}
   else{result.inline_lines.push(piece.lines.to_vec());result.inline_utf8.push(piece.non_boundaries.to_vec());}
  }
 }
 if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE prepared layout publication: pages={} authored={} reused={} inline={}",result.pages.len(),authored_count,reused_count,result.inline_lines.iter().zip(&result.inline_utf8).filter(|(a,b)|!a.is_empty()||!b.is_empty()).count());}
 Ok(result)
}
pub(super) fn restore(store:&dm_store::Store,pages:&[Key],pack:&[(String,usize)],lines:&mut[Vec<usize>],utf8:&mut[Vec<usize>])->io::Result<(BTreeMap<[u8;32],Handle>,Vec<PageReceipt>)>{
 if pages.len()!=pack.len().div_ceil(128)||pages.len()>128{return Err(io::Error::other("prepared layout page count"));}
 let query=QueryResults::new(store.clone(),LAYOUTS)?;let mut inventory=BTreeMap::new();let mut receipts=Vec::with_capacity(pages.len());
 for(page_index,page)in pages.iter().enumerate(){
  if page.namespace!=PAGES||page.name.len()!=64{return Err(io::Error::other("prepared layout page identity"));}
  let batch=store.read_many_bounded(std::slice::from_ref(page),LIMIT,LIMIT,None)?;
  let bytes=batch.values[0].as_ref().ok_or_else(||io::Error::other("prepared layout page missing"))?;
  if format!("{:x}",Sha256::digest(bytes))!=page.name{return Err(io::Error::other("prepared layout page digest"));}
  let descriptors=serde_json::from_slice::<BoundedPage>(bytes).map_err(io::Error::other)?.0;
  receipts.push(PageReceipt{identity:page_identity(&descriptors),root:page.clone()});
  let start=page_index*128;let end=(start+128).min(pack.len());
  if descriptors.len()!=end-start{return Err(io::Error::other("prepared layout page coverage"));}
  let requested=descriptors.into_iter().enumerate().filter_map(|(index,value)|value.map(|value|(start+index,value))).collect::<Vec<_>>();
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
 Ok((inventory,receipts))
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
