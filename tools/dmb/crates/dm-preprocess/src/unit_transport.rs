//! Ordinary include metadata and addressed output share one owned publication.
use super::*;
use dm_store::{Commit,Key,ProducerStage,RootPin,Store};
pub(super) const MAGIC:&[u8]=b"DMPPU01";
#[derive(Serialize,Deserialize)]
struct Transport{version:u8,extent:usize,#[serde(deserialize_with="metadata_bytes")] metadata:Vec<u8>,#[serde(deserialize_with="piece_rows")] pieces:Vec<(output_segments::PieceLayout,dm_store::QueryResultDescriptor)>}
fn bounded<'de,D:serde::Deserializer<'de>,T:Deserialize<'de>,const N:usize>(d:D)->Result<Vec<T>,D::Error>{
 struct Rows<T,const N:usize>(std::marker::PhantomData<T>);
 impl<'de,T:Deserialize<'de>,const N:usize> serde::de::Visitor<'de> for Rows<T,N>{
  type Value=Vec<T>;
  fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"at most {N} rows")}
  fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut a:A)->Result<Self::Value,A::Error>{let mut rows=Vec::new();while let Some(row)=a.next_element()?{if rows.len()==N{return Err(serde::de::Error::custom("unit transport row bound"));}rows.push(row);}Ok(rows)}
 }
 d.deserialize_seq(Rows::<T,N>(std::marker::PhantomData))
}
fn metadata_bytes<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<u8>,D::Error>{bounded::<D,u8,32768>(d)}
fn piece_rows<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<(output_segments::PieceLayout,dm_store::QueryResultDescriptor)>,D::Error>{bounded::<D,_,1022>(d)}
struct Sink(Vec<u8>);
impl std::io::Write for Sink{
 fn write(&mut self,bytes:&[u8])->std::io::Result<usize>{if self.0.len().saturating_add(bytes.len())>PUBLICATION_BYTES{return Err(std::io::Error::other("unit transport exceeds bound"));}self.0.extend_from_slice(bytes);Ok(bytes.len())}
 fn flush(&mut self)->std::io::Result<()>{Ok(())}
}
fn encode<T:Serialize>(value:&T)->Result<Vec<u8>,String>{let mut sink=Sink(Vec::new());serde_json::to_writer(&mut sink,value).map_err(|e|e.to_string())?;Ok(sink.0)}
pub(super) fn publish(store:&Store,file:&Path,entry:&CachedUnit,stage:&ProducerStage,encoding_ns:&AtomicU64)->Result<(Vec<u8>,Vec<Key>,Vec<Key>),String>{
 if entry.output_extent>MAX_CACHED_LEAF_BYTES{return Err("unit output extent exceeds bound".into());}
 let mut disk=DiskEntry::from(entry);disk.output_text.clear();let mut complete=Vec::new();
 if !entry.child_recipes.is_empty(){let(root,rows)=child_results_disk::publish_owned(store,&entry.child_recipes,&entry.recipe_project,stage)?;disk.recipe_transport=root;complete.extend(rows);if let Some(node)=&entry.dependency_node{disk.dependencies=node.flatten(&entry.recipe_project,MAX_CACHED_PATHS).ok_or("unit recipe closure exceeds bound")?;}}
 let fallback;let segments=if entry.segments.is_empty()&&!entry.output_text.is_empty(){let text:Arc<str>=Arc::from(entry.output_text.as_ref());fallback=vec![output_segments::PieceLayout::from_text(&text).segment(text,None)];fallback.as_slice()}else{entry.segments.as_ref()};
 let published=piece_publication::publish_segments(store,segments,entry.output_extent)?;
 let mut children=published.descriptors.iter().map(|row|row.locator()).collect::<Vec<_>>();
 for keys in children.chunks(256){let witnesses=store.witness_many(keys,1024*1024,None).map_err(|e|e.to_string())?;match stage.retain_named(&witnesses,None).map_err(|e|e.to_string())?{Commit::Applied=>{},Commit::Conflict=>return Err("unit piece handoff conflict".into())}}
 complete.extend(published.complete.iter().cloned());
 let started=std::time::Instant::now();let bytes=encode(&disk)?;encoding_ns.fetch_add(started.elapsed().as_nanos().min(u64::MAX as u128)as u64,Ordering::Relaxed);
 let(metadata,rows,new)=query_results::publish_owned(store,file,&disk,&bytes,stage)?;children.extend(rows);complete.extend(new);
 if children.len()>1024{return Err("unit transport fanout exceeds bound".into());}
 let root=Transport{version:1,extent:entry.output_extent,metadata,pieces:published.layouts.into_iter().zip(published.descriptors).collect()};
 let mut bytes=MAGIC.to_vec();bytes.extend(encode(&root)?);if bytes.len()>PUBLICATION_BYTES{return Err("unit transport header exceeds bound".into());}Ok((bytes,children,complete))
}
pub(super) fn read(store:&Store,bytes:&[u8],project:&Path,pin:&RootPin)->Result<CachedUnit,String>{
 if !bytes.starts_with(MAGIC)||bytes.len()>PUBLICATION_BYTES{return Err("invalid unit transport header".into());}
 let root:Transport=serde_json::from_slice(&bytes[MAGIC.len()..]).map_err(|e|e.to_string())?;
 if root.version!=1||root.extent>MAX_CACHED_LEAF_BYTES||root.pieces.len()>1022||root.metadata.len()>32*1024{return Err("unit transport shape exceeds bound".into());}
 let decoded=query_results::read(store,&root.metadata)?;let disk:DiskEntry=serde_json::from_slice(&decoded).map_err(|e|e.to_string())?;
 if !disk.output_text.is_empty()||disk.output_extent!=root.extent||!disk.origins.valid(){return Err("unit transport metadata mismatch".into());}
 let mut extent=0usize;let mut segments=Vec::with_capacity(root.pieces.len());
 for(layout,descriptor)in root.pieces{if layout.len>MAX_CACHED_LEAF_BYTES||!layout.valid()||layout.digest!=*descriptor.digest().as_bytes(){return Err("unit piece receipt mismatch".into());}extent=extent.checked_add(layout.len).ok_or("unit extent overflow")?;segments.push(output_segments::addressed(&layout,Arc::from(""),&descriptor,store,pin));}
 if extent!=root.extent{return Err("unit piece coverage mismatch".into());}
 let mut unit=CachedUnit::from(disk);unit.segments=segments.into();unit.recipe_project=project.to_path_buf();
 if let Some(descriptor)=&unit.recipe_transport{let(recipes,node)=child_results_disk::read(store,descriptor,project,&unit.dependencies)?;unit.child_recipes=recipes;unit.dependency_node=Some(node);}
 if !unit.valid_digests(){return Err("unit emission receipt mismatch".into());}Ok(unit)
}
