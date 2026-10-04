//! Scoped ownership of ordinary expansion variants. Pages contain locators,
//! not expanded text; the accepted root pins their complete unit closures.
use super::{BLOB_NAMESPACE,MAX_CACHED_PATHS,cache_compiler_fingerprint,normalize};
use dm_store::{Store,Key,ReadWitness,RootPin,Commit};
use serde::{Serialize,Deserialize};
use sha2::{Digest,Sha256};
use std::{collections::BTreeMap,path::{Path,PathBuf}};
const ROWS:usize=128;
const PAGE_BYTES:usize=64*1024;
const INDEX_BYTES:usize=4*1024*1024;
const MAX_PAGES:usize=64;
#[derive(Serialize,Deserialize)]
struct Row {path:PathBuf,#[serde(deserialize_with="variants")] variants:Vec<String>,directory:Option<Key>}
#[derive(Serialize,Deserialize)]
struct Page {version:u8,#[serde(deserialize_with="rows")] rows:Vec<Row>}
#[derive(Clone,Serialize,Deserialize)]
struct PageRef {digest:String,bytes:usize,rows:usize}
#[derive(Serialize,Deserialize)]
struct Root {version:u8,compiler:String,rows:usize,#[serde(deserialize_with="pages")] pages:Vec<PageRef>}
fn bounded<'de,D:serde::Deserializer<'de>,T:Deserialize<'de>,const N:usize>(d:D)->Result<Vec<T>,D::Error>{
 struct Items<T,const N:usize>(std::marker::PhantomData<T>);
 impl<'de,T:Deserialize<'de>,const N:usize> serde::de::Visitor<'de> for Items<T,N>{type Value=Vec<T>;
  fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"at most {N} index items")}
  fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{
   let mut items=Vec::with_capacity(seq.size_hint().unwrap_or(0).min(N));
   while let Some(item)=seq.next_element()?{if items.len()==N{return Err(serde::de::Error::custom("unit index item bound exceeded"));}items.push(item);}Ok(items)
  }
 }d.deserialize_seq(Items::<T,N>(std::marker::PhantomData))
}
fn variants<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<String>,D::Error>{bounded::<D,String,2>(d)}
fn rows<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<Row>,D::Error>{bounded::<D,Row,ROWS>(d)}
fn pages<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<PageRef>,D::Error>{bounded::<D,PageRef,MAX_PAGES>(d)}
fn digest(bytes:&[u8])->String{format!("{:x}",Sha256::digest(bytes))}
fn valid_digest(text:&str)->bool{text.len()==64&&text.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))}
struct PageSink(Vec<u8>);
impl std::io::Write for PageSink{
 fn write(&mut self,bytes:&[u8])->std::io::Result<usize>{
  if self.0.len().checked_add(bytes.len()).is_none_or(|size|size>PAGE_BYTES){return Err(std::io::Error::other("unit index encoded page exceeds bound"));}
  self.0.extend_from_slice(bytes);Ok(bytes.len())
 }
 fn flush(&mut self)->std::io::Result<()>{Ok(())}
}
fn encode(value:&impl Serialize)->Result<Vec<u8>,String>{
 let mut sink=PageSink(Vec::new());value.serialize(&mut rmp_serde::Serializer::new(&mut sink).with_struct_map()).map_err(|e|e.to_string())?;Ok(sink.0)
}
fn namespace()->String{format!("preprocess-unit-index-v1-{}",cache_compiler_fingerprint())}
fn publisher(store:&Store,scope:&Path)->Result<dm_store::ScopedRootPublisher,String>{
 dm_store::ScopedRootPublisher::new(store.clone(),"preprocess-unit-index-current-v1",
  &format!("{}\0{}",cache_compiler_fingerprint(),normalize(scope.to_path_buf()).to_string_lossy())).map_err(|e|e.to_string())
}
fn key(kind:&str,name:&str)->Key{Key::new(format!("{}-{kind}",namespace()),name)}
fn witness(key:Key,bytes:&[u8])->ReadWitness{ReadWitness{key,value_digest:Some(digest(bytes))}}
fn applied(result:Commit)->Result<(),String>{if result==Commit::Applied{Ok(())}else{Err("unit index ownership publication conflicted".into())}}
fn current_root(store:&Store,scope:&Path)->Result<Option<(Root,RootPin)>,String>{
 let Some(pin)=publisher(store,scope)?.pin_current(None).map_err(|e|e.to_string())? else{return Ok(None);};
 if !valid_digest(&pin.root().name)||pin.root().namespace!=key("roots","").namespace{return Err("unit index root namespace mismatch".into());}
 let read=store.read_many_bounded(std::slice::from_ref(pin.root()),PAGE_BYTES,PAGE_BYTES,None).map_err(|e|e.to_string())?;
 let bytes=read.values.into_iter().next().flatten().ok_or("pinned unit index root missing")?;
 if digest(&bytes)!=pin.root().name{return Err("unit index root identity mismatch".into());}
 let root:Root=rmp_serde::from_slice(&bytes).map_err(|e|e.to_string())?;
 if root.version!=1||root.compiler!=cache_compiler_fingerprint()||root.rows>MAX_CACHED_PATHS{return Err("unit index root schema mismatch".into());}
 let mut total=0usize;let mut count=0usize;
 for page in &root.pages{
  if !valid_digest(&page.digest)||page.rows==0||page.rows>ROWS||page.bytes>PAGE_BYTES{return Err("invalid unit index page descriptor".into());}
  total=total.checked_add(page.bytes).ok_or("unit index size overflow")?;count=count.checked_add(page.rows).ok_or("unit index row overflow")?;
 }
 if total>INDEX_BYTES||count!=root.rows{return Err("unit index root extent mismatch".into());}
 Ok(Some((root,pin)))
}
pub(super) struct Reuse<'a>{pub pin:&'a RootPin,pub index:&'a BTreeMap<PathBuf,Vec<String>>,pub changed:&'a[PathBuf]}
pub(super) fn publish(store:&Store,scope:&Path,index:&BTreeMap<PathBuf,Vec<String>>,directories:&BTreeMap<PathBuf,Key>,reuse:Option<Reuse<'_>>)->Result<RootPin,String>{
 let started=std::time::Instant::now();
 if index.len()>MAX_CACHED_PATHS{return Err("unit index path bound exceeded".into());}
 let outer=store.begin_producer_stage(None).map_err(|e|e.to_string())?;
 // This accepted, pinned producer root licenses its unchanged page roster.
 // A matching digest alone from an unrelated cache lookup is insufficient.
 let prior=current_root(store,scope)?;
 // The caller's accepted roster and pin are one producer snapshot. A
 // concurrent scoped publisher or a changed sorted roster disables delta reuse.
 let delta=reuse.filter(|reuse|prior.as_ref().is_some_and(|(root,pin)|pin.root()==reuse.pin.root()&&root.rows==reuse.index.len())&&reuse.index.keys().eq(index.keys()));
 let changed:std::collections::BTreeSet<_>=delta.as_ref().map(|reuse|reuse.changed.iter().collect()).unwrap_or_default();
 let mut producer_pages=0usize;
 let known:BTreeMap<_,_>=prior.as_ref().map(|(root,_)|root.pages.iter().map(|page|(page.digest.as_str(),(page.bytes,page.rows))).collect()).unwrap_or_default();
 let mut root=Root{version:1,compiler:cache_compiler_fingerprint(),rows:index.len(),pages:Vec::new()};
 let ordered:Vec<_>=index.iter().collect();let mut total=0usize;let mut complete=Vec::new();let mut reused=Vec::new();
 for(ordinal,group)in ordered.chunks(ROWS).enumerate(){
  if delta.is_some()&&group.iter().all(|(path,_)|!changed.contains(path)){
   let page=prior.as_ref().and_then(|(root,_)|root.pages.get(ordinal)).ok_or("unit index producer page is missing")?;
   if page.rows!=group.len(){return Err("unit index producer page extent mismatch".into());}
   total=total.checked_add(page.bytes).ok_or("unit index size overflow")?;
   if total>INDEX_BYTES{return Err("unit index transport bound exceeded".into());}
   reused.push(ReadWitness{key:key("pages",&page.digest),value_digest:Some(page.digest.clone())});root.pages.push(page.clone());producer_pages+=1;continue;
  }
  let mut children=Vec::new();let mut page=Page{version:1,rows:Vec::with_capacity(group.len())};
  let mut strings=0usize;
  for &(path,variants) in group{
   if path.as_os_str().is_empty()||variants.len()>2||variants.iter().any(|name|!valid_digest(name)){return Err("invalid unit index row".into());}
   let path_bytes=path.to_str().ok_or("unit index path cannot be serialized")?.len();
   let directory_bytes=directories.get(path).map_or(0,|key|key.namespace.len().saturating_add(key.name.len()));
   strings=strings.checked_add(path_bytes).and_then(|sum|sum.checked_add(variants.len()*64)).and_then(|sum|sum.checked_add(directory_bytes)).ok_or("unit index string charge overflow")?;
   if strings>PAGE_BYTES{return Err("unit index row strings exceed page bound".into());}
   let directory=directories.get(path).cloned();
   if let Some(directory)=&directory{children.push(directory.clone());}
   else{children.extend(variants.iter().map(|name|Key::new(BLOB_NAMESPACE,name)));}
   page.rows.push(Row{path:path.clone(),variants:variants.clone(),directory});
  }
  let bytes=encode(&page)?;
  total=total.checked_add(bytes.len()).ok_or("unit index size overflow")?;
  if bytes.len()>PAGE_BYTES||total>INDEX_BYTES||root.pages.len()==MAX_PAGES{return Err("unit index transport bound exceeded".into());}
  let name=digest(&bytes);let page_key=key("pages",&name);let proof=witness(page_key.clone(),&bytes);
  if known.get(name.as_str())==Some(&(bytes.len(),page.rows.len())){
   reused.push(proof);root.pages.push(PageRef{digest:name,bytes:bytes.len(),rows:page.rows.len()});continue;
  }
  children.sort_unstable();children.dedup();
  let stage=store.begin_producer_stage(None).map_err(|e|e.to_string())?;
  let observed=store.witness_many(&children,1024*1024,None).map_err(|e|e.to_string())?;
  if observed.iter().any(|row|row.value_digest.is_none()){return Err("unit index child is missing".into());}
  applied(stage.retain_named(&observed,None).map_err(|e|e.to_string())?)?;
  let edges=BTreeMap::from([(page_key.clone(),children)]);
  applied(stage.write_named_owned(&[dm_store::Change::Put(page_key,bytes.clone())],&edges,None).map_err(|e|e.to_string())?)?;
  applied(outer.retain_named(std::slice::from_ref(&proof),None).map_err(|e|e.to_string())?)?;
  root.pages.push(PageRef{digest:name,bytes:bytes.len(),rows:page.rows.len()});complete.push(proof);
 }
 // All unchanged pages transfer in one bounded exact-witness transaction while
 // the old scoped reader pin still protects their complete closures.
 applied(outer.retain_named(&reused,None).map_err(|e|e.to_string())?)?;
 let bytes=encode(&root)?;
 if bytes.len()>PAGE_BYTES{return Err("unit index root exceeds bound".into());}
 let root_key=key("roots",&digest(&bytes));let proof=witness(root_key.clone(),&bytes);
 let edges=BTreeMap::from([(root_key.clone(),root.pages.iter().map(|page|key("pages",&page.digest)).collect())]);
 applied(outer.write_named_owned(&[dm_store::Change::Put(root_key,bytes)],&edges,None).map_err(|e|e.to_string())?)?;
 let pin=publisher(store,scope)?.publish(&proof,None).map_err(|e|e.to_string())?;
 complete.push(proof);applied(store.mark_retirable_roots(&complete,None).map_err(|e|e.to_string())?)?;
 if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE scoped unit index publication: paths={} pages={} producer_pages={} reused_pages={} encoded_bytes={} seconds={:.3}",index.len(),root.pages.len(),producer_pages,reused.len(),total,started.elapsed().as_secs_f64());}
 Ok(pin)
}
pub(super) type Restored=(BTreeMap<PathBuf,Vec<String>>,BTreeMap<PathBuf,Key>,RootPin);
pub(super) fn restore(store:&Store,scope:&Path)->Result<Option<Restored>,String>{
 let started=std::time::Instant::now();
 let Some((root,pin))=current_root(store,scope)? else{return Ok(None);};
 let mut index=BTreeMap::new();let mut directories=BTreeMap::new();let mut total=0usize;
 let page_count=root.pages.len();for descriptor in root.pages{
  if !valid_digest(&descriptor.digest)||descriptor.rows==0||descriptor.rows>ROWS||descriptor.bytes>PAGE_BYTES{return Err("invalid unit index page descriptor".into());}
  total=total.checked_add(descriptor.bytes).ok_or("unit index size overflow")?;if total>INDEX_BYTES{return Err("unit index extent exceeds bound".into());}
  let read=store.read_many_bounded(&[key("pages",&descriptor.digest)],PAGE_BYTES,PAGE_BYTES,None).map_err(|e|e.to_string())?;
  let bytes=read.values.into_iter().next().flatten().ok_or("pinned unit index page missing")?;
  if bytes.len()!=descriptor.bytes||digest(&bytes)!=descriptor.digest{return Err("unit index page identity mismatch".into());}
  let page:Page=rmp_serde::from_slice(&bytes).map_err(|e|e.to_string())?;
  if page.version!=1||page.rows.len()!=descriptor.rows{return Err("unit index page schema mismatch".into());}
  for row in page.rows{
   if row.path.as_os_str().is_empty()||row.variants.iter().any(|name|!valid_digest(name))||index.contains_key(&row.path)||index.len()==MAX_CACHED_PATHS{return Err("invalid unit index row inventory".into());}
   if let Some(directory)=row.directory{directories.insert(row.path.clone(),directory);}
   index.insert(row.path,row.variants);
  }
 }
 if index.len()!=root.rows{return Err("unit index row extent mismatch".into());}
 if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE scoped unit index restore: paths={} pages={} encoded_bytes={} seconds={:.3}",index.len(),page_count,total,started.elapsed().as_secs_f64());}
 Ok(Some((index,directories,pin)))
}
