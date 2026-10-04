//! Reusable physical declaration prefix, independent of procedure overlays.
//! Current transport streams bounded compressed chunks under one pinned head.
//! Addressed strings stay in the same owned store; v3 envelopes are read-only
//! compatibility. Current procedure syntax is replayed from source handles.
use super::*;
const MAX_ENCODED:usize=32*1024*1024;
const MAX_DECODED:usize=256*1024*1024;
const NAMESPACE:&str="declaration-allocation-base-v3";
#[path="declaration_base_receipts.rs"]
mod source_receipts;
pub(super) use source_receipts::{Receipts,OwnerAllocationPolicy};
pub(crate) struct DeclarationBase {
 pub image:dm_output::wire_image::WireImageBuilder,pub strings:StringIndexRecipe,
 pub proc_paths:ProcPaths,pub class_paths:ClassPaths,
 pub metadata:TypeMetadataState,pub dynamic:Vec<PendingDynamic>,
 pub globals:Globals,pub global_types:GlobalTypes,
 pub field_types:OwnerFieldTypes,pub type_order:Vec<usize>,
}
#[derive(Serialize,Deserialize)]
struct BaseWire {image:dm_output::wire_image::PhysicalSnapshot,strings:StringIndexRecipe,
 #[serde(default)] named_directory_v2:Option<NamedDirectory>,
 proc_paths:ProcPaths,class_paths:ClassPaths,
 metadata:TypeMetadataState,dynamic:Vec<PendingDynamic>,
 globals:Globals,global_types:GlobalTypes,
 field_types:OwnerFieldTypes,type_order:Vec<usize>,
}
/// Borrow the current producer result while encoding. The retained allocation
/// prefix remains authoritative; only export_snapshot creates transport handles.
/// Field names/order match BaseWire, retaining its existing on-disk schema.
#[derive(Serialize)]
struct BorrowedBaseWire<'a> {
 named_directory_v2:&'a Option<NamedDirectory>,
 image:dm_output::wire_image::PhysicalSnapshot,
 strings:&'a StringIndexRecipe,
 proc_paths:&'a ProcPaths,class_paths:&'a ClassPaths,
 metadata:&'a TypeMetadataState,dynamic:&'a [PendingDynamic],
 globals:&'a Globals,global_types:&'a GlobalTypes,
 field_types:&'a OwnerFieldTypes,type_order:&'a [usize],
}
const RESULTS:&str="declaration-base-results-v4";
const SELECTORS:&str="declaration-base-selectors-v4";
const SCOPES:&str="declaration-base-scopes-v1";
const CHUNK:usize=512*1024;
#[derive(Clone,Serialize,Deserialize)]
struct ChunkRef{raw:usize,encoded:usize,result:dm_store::QueryResultDescriptor}
#[derive(Clone,Serialize,Deserialize)]
struct Head{version:u8,input:String,raw:usize,encoded:usize,digest:[u8;32],#[serde(deserialize_with="bounded_chunks")]chunks:Vec<ChunkRef>}
fn bounded_chunks<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<ChunkRef>,D::Error>{struct Rows;impl<'de>serde::de::Visitor<'de> for Rows{type Value=Vec<ChunkRef>;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"bounded declaration chunks")}fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{let mut rows=Vec::new();while let Some(row)=seq.next_element()?{if rows.len()>=MAX_DECODED/CHUNK{return Err(serde::de::Error::custom("declaration chunk count"));}rows.push(row);}Ok(rows)}}d.deserialize_seq(Rows)}
#[derive(Clone)]
pub(super) struct EncodedBase{bytes:Arc<Vec<u8>>,store:Option<Store>,head:Option<Head>,pin:Option<dm_store::RootPin>}
impl EncodedBase{pub(super) fn resident_bytes(&self)->usize{std::mem::size_of::<Self>()+self.bytes.capacity()+self.pin.as_ref().map_or(0,dm_store::RootPin::retained_bytes)+self.head.as_ref().map_or(0,|head|head.input.capacity()+head.chunks.capacity()*std::mem::size_of::<ChunkRef>()+head.chunks.len()*512)}}
fn invalid(message:&str)->std::io::Error{std::io::Error::new(std::io::ErrorKind::InvalidData,message)}
fn applied(commit:dm_store::Commit)->std::io::Result<()>{if commit==dm_store::Commit::Applied{Ok(())}else{Err(std::io::Error::new(std::io::ErrorKind::WouldBlock,"declaration base publication conflict"))}}
struct Sink{results:dm_store::QueryResults,stage:dm_store::ProducerStage,buffer:Vec<u8>,pending:Vec<dm_store::QueryResultRecord>,lengths:Vec<(usize,usize)>,chunks:Vec<ChunkRef>,raw:usize,encoded:usize,hash:Sha256}
impl Sink{
 fn flush_chunk(&mut self)->std::io::Result<()>{if self.buffer.is_empty(){return Ok(());}let raw=self.buffer.len();let payload=lz4_flex::compress_prepend_size(&self.buffer);self.encoded=self.encoded.checked_add(payload.len()).filter(|length|*length<=MAX_ENCODED).ok_or_else(||invalid("declaration encoded extent"))?;if self.chunks.len()+self.pending.len()>=MAX_DECODED/CHUNK{return Err(invalid("declaration chunk count"));}let key=format!("chunk:{:x}",Sha256::digest(&self.buffer));self.lengths.push((raw,payload.len()));self.pending.push(dm_store::QueryResultRecord{key,payload,dependencies:Vec::new()});self.buffer.clear();if self.pending.len()>=4{self.flush_records()?;}Ok(())}
 fn flush_records(&mut self)->std::io::Result<()>{if self.pending.is_empty(){return Ok(());}let published=self.results.publish_owned(&self.pending,&self.stage,None)?;if published.len()!=self.lengths.len(){return Err(invalid("declaration chunk publication extent"));}for((raw,encoded),result)in self.lengths.drain(..).zip(published){self.chunks.push(ChunkRef{raw,encoded,result});}self.pending.clear();Ok(())}
}
impl std::io::Write for Sink{
 fn write(&mut self,mut bytes:&[u8])->std::io::Result<usize>{let length=bytes.len();if self.raw.checked_add(length).is_none_or(|raw|raw>MAX_DECODED){return Err(invalid("declaration raw extent"));}self.raw+=length;self.hash.update(bytes);while !bytes.is_empty(){let take=(CHUNK-self.buffer.len()).min(bytes.len());self.buffer.extend_from_slice(&bytes[..take]);bytes=&bytes[take..];if self.buffer.len()==CHUNK{self.flush_chunk()?;}}Ok(length)}
 fn flush(&mut self)->std::io::Result<()>{self.flush_chunk()?;self.flush_records()}
}
pub(super) fn encode(base:&mut DeclarationBase,cache_root:&Path,input:&str,scope:&str)->std::io::Result<EncodedBase>{
 let store=Store::open(cache_root.join("declaration-fragments.redb"))?;let results=dm_store::QueryResults::new(store.clone(),RESULTS)?;let (image,string_stage)=base.image.export_snapshot_addressed_strings(&store)?;let string_root=image.string_ownership_key().ok_or_else(||invalid("declaration string root missing"))?;let named_procedure_roots=image.named_procedure_ownership_keys();let stage=store.begin_producer_stage(None)?;let mut image_roots=vec![string_root.clone()];if let Some(root)=image.list_ownership_key(){image_roots.push(root);}image_roots.extend(named_procedure_roots.iter().cloned());let string_witness=store.witness_many(&image_roots,8192,None)?;if string_witness.iter().any(|row|row.value_digest.is_none()){return Err(invalid("declaration string root disappeared"));}applied(stage.retain_named(&string_witness,None)?)?;
 let (class_paths,class_root)=base.class_paths.capture_owned(&store,&stage)?;
 let (globals,globals_root)=base.globals.capture_owned(&store,&stage)?;
 let (global_types,global_types_root)=base.global_types.capture_owned(&store,&stage)?;
 let (proc_paths,proc_root)=base.proc_paths.capture_owned(&store,&stage)?;
 let metadata_roots=base.metadata.capture_maps(&store,&stage)?;
 let captured_names=if let Some(frontier)=&base.metadata.binding_receipts{frontier.lock().unwrap_or_else(|error|error.into_inner()).capture_base_directory(&base.image,&store,&stage)?}else{None};
 let (named_directory,named_root)=match captured_names{Some((map,key))=>(Some(map),Some(key)),None=>(None,None)};
 // Each captured map independently pins its authenticated root. Retain these
 // safe live producers even if a later head publication fails; no eligible
 // declaration head is published until it owns both roots below. Borrowing
 // metadata avoids cloning its unrelated per-class phase inventories.

 let wire=BorrowedBaseWire{named_directory_v2:&named_directory,image,strings:&base.strings,proc_paths:&proc_paths,class_paths:&class_paths,metadata:&base.metadata,dynamic:&base.dynamic,globals:&globals,global_types:&global_types,field_types:&base.field_types,type_order:&base.type_order};
 let mut sink=Sink{results,stage,buffer:Vec::with_capacity(CHUNK),pending:Vec::new(),lengths:Vec::new(),chunks:Vec::new(),raw:0,encoded:0,hash:Sha256::new()};wire.serialize(&mut rmp_serde::Serializer::new(&mut sink).with_struct_map()).map_err(std::io::Error::other)?;std::io::Write::flush(&mut sink)?;
 let head=Head{version:4,input:input.to_owned(),raw:sink.raw,encoded:sink.encoded,digest:sink.hash.finalize().into(),chunks:sink.chunks};let bytes=rmp_serde::to_vec_named(&head).map_err(std::io::Error::other)?;if bytes.len()>1024*1024{return Err(invalid("declaration head byte bound"));}let key=format!("head:{:x}",Sha256::digest(&bytes));let mut children:Vec<_>=head.chunks.iter().map(|chunk|chunk.result.locator()).collect();children.extend(image_roots);children.push(class_root);children.push(globals_root);children.push(global_types_root);children.push(proc_root);children.extend(metadata_roots);children.extend(named_root.into_iter().flatten());let descriptor=sink.results.publish_owned(&[dm_store::QueryResultRecord{key,payload:bytes.clone(),dependencies:children}],&sink.stage,None)?.pop().ok_or_else(||invalid("declaration head extent"))?;
 let witness=store.witness_many(&[descriptor.locator()],4096,None)?.pop().ok_or_else(||invalid("declaration head witness"))?;let mut publisher=dm_store::ScopedRootPublisher::new(store.clone(),SCOPES,scope)?;let pin=publisher.publish(&witness,None)?;
 let selectors=dm_store::PackedRecords::new(store.clone(),SELECTORS)?;let selector=selectors.locator_key(input);let observed=store.witness_many(std::slice::from_ref(&selector),4096,None)?.pop().ok_or_else(||invalid("declaration selector observation"))?;
 // A producer input names one reusable immutable result. Preserve a prior
 // result rather than rewriting an eligible selector for a different physical
 // encoding of the same logical prefix. The scoped alias owns this generation.
 if observed.value_digest.is_none(){let payload=rmp_serde::to_vec(&descriptor).map_err(std::io::Error::other)?;let dependencies=BTreeMap::from([(selector,vec![descriptor.locator()])]);applied(selectors.write_many_owned(&[(input.to_owned(),payload)],&dependencies,&sink.stage,None)?)?;}
 // Complete head and scoped pin now own both stages. Legacy cross-store code
 // and typed page roots remain explicitly protected by their existing policy.
 string_stage.mark_complete_packed_members(None)?;sink.stage.mark_complete_packed_members(None)?;base.class_paths=class_paths;base.globals=globals;base.global_types=global_types;base.proc_paths=proc_paths;
 Ok(EncodedBase{bytes:Arc::new(bytes),store:Some(store),head:Some(head),pin:Some(pin)})
}
struct Reader<'a>{results:dm_store::QueryResults,head:&'a Head,chunk:usize,buffer:Vec<u8>,at:usize,consumed:usize,hash:Sha256,checked:bool}
impl std::io::Read for Reader<'_>{fn read(&mut self,out:&mut[u8])->std::io::Result<usize>{if out.is_empty(){return Ok(0);}if self.at==self.buffer.len(){if self.chunk==self.head.chunks.len(){if !self.checked{if self.consumed!=self.head.raw||self.hash.clone().finalize().as_slice()!=self.head.digest{return Err(invalid("declaration stream identity/extent"));}self.checked=true;}return Ok(0);}let descriptor=&self.head.chunks[self.chunk];let bytes=self.results.read_many(&[descriptor.result.clone()],1024*1024,1024*1024,None)?.pop().flatten().ok_or_else(||invalid("declaration chunk missing"))?;if bytes.len()!=descriptor.encoded||bytes.len()<4||u32::from_le_bytes(bytes[..4].try_into().map_err(|_|invalid("declaration compressed prefix"))?) as usize!=descriptor.raw{return Err(invalid("declaration chunk compressed extent"));}self.buffer=lz4_flex::decompress_size_prepended(&bytes).map_err(std::io::Error::other)?;if self.buffer.len()!=descriptor.raw||descriptor.result.key()!=format!("chunk:{:x}",Sha256::digest(&self.buffer)){return Err(invalid("declaration chunk identity"));}self.chunk+=1;self.at=0;}
 let length=out.len().min(self.buffer.len()-self.at);out[..length].copy_from_slice(&self.buffer[self.at..self.at+length]);self.hash.update(&out[..length]);self.at+=length;self.consumed+=length;Ok(length)}}
fn validate(head:&Head,input:&str)->std::io::Result<()>{if head.version!=4||head.input!=input||head.raw>MAX_DECODED||head.encoded>MAX_ENCODED||head.chunks.is_empty()||head.chunks.len()>MAX_DECODED/CHUNK||head.chunks.iter().any(|chunk|chunk.raw==0||chunk.raw>CHUNK||chunk.encoded>1024*1024)||head.chunks.iter().fold(0usize,|sum,chunk|sum.saturating_add(chunk.raw))!=head.raw||head.chunks.iter().fold(0usize,|sum,chunk|sum.saturating_add(chunk.encoded))!=head.encoded{return Err(invalid("declaration head shape"));}Ok(())}
pub(super) fn decode(encoded:&EncodedBase,code:Arc<dm_output::wire_image::CodeObjectStore>)->std::io::Result<DeclarationBase>{
 let mut wire:BaseWire=if let(Some(store),Some(head))=(&encoded.store,&encoded.head){validate(head,&head.input)?;let mut reader=Reader{results:dm_store::QueryResults::new(store.clone(),RESULTS)?,head,chunk:0,buffer:Vec::new(),at:0,consumed:0,hash:Sha256::new(),checked:false};let wire=BaseWire::deserialize(&mut rmp_serde::Deserializer::new(&mut reader)).map_err(std::io::Error::other)?;let mut trailing=[0;1];if std::io::Read::read(&mut reader,&mut trailing)?!=0{return Err(invalid("declaration trailing bytes"));}wire}else{let bytes=encoded.bytes.as_slice();if bytes.len()>MAX_ENCODED||bytes.len()<4||u32::from_le_bytes(bytes[..4].try_into().map_err(|_|invalid("legacy declaration prefix"))?)as usize>MAX_DECODED{return Err(invalid("legacy declaration extent"));}let raw=lz4_flex::decompress_size_prepended(bytes).map_err(std::io::Error::other)?;rmp_serde::from_slice(&raw).map_err(std::io::Error::other)?};
 if let Some(store)=&encoded.store{wire.class_paths.bind(store)?;wire.globals.bind(store)?;wire.global_types.bind(store)?;wire.proc_paths.bind(store)?;wire.metadata.bind_maps(store)?;}
 let image=if let Some(store)=&encoded.store{dm_output::wire_image::WireImageBuilder::restore_snapshot_addressed(wire.image,code,store)?}else{dm_output::wire_image::WireImageBuilder::restore_snapshot(wire.image,code)?};if let (Some(store),Some(mut directory))=(&encoded.store,wire.named_directory_v2){directory.bind(store)?;let mut frontier=BindingReceiptFrontier::default();frontier.attach_base_directory(&image,directory).map_err(std::io::Error::other)?;wire.metadata.binding_receipts=Some(Arc::new(std::sync::Mutex::new(frontier)));}Ok(DeclarationBase{image,strings:wire.strings,proc_paths:wire.proc_paths,class_paths:wire.class_paths,metadata:wire.metadata,dynamic:wire.dynamic,globals:wire.globals,global_types:wire.global_types,field_types:wire.field_types,type_order:wire.type_order})
}
pub(super) fn load(cache_root:&Path,input:&str,scope:&str)->std::io::Result<Option<EncodedBase>>{
 let store=Store::open(cache_root.join("declaration-fragments.redb"))?;
 let current=dm_store::ScopedRootPublisher::new(store.clone(),SCOPES,scope)?;
 if let Some(pin)=current.pin_current(None)?{let packed=dm_store::PackedRecords::new(store.clone(),RESULTS)?;if packed.locator_key(&pin.root().name)!=*pin.root(){return Err(invalid("declaration scoped head namespace"));}let bytes=packed.read_many(&[pin.root().name.clone()],1024*1024,1024*1024,None)?.pop().flatten().ok_or_else(||invalid("declaration scoped head missing"))?;let head:Head=rmp_serde::from_slice(&bytes).map_err(std::io::Error::other)?;validate(&head,&head.input)?;if head.input==input{return Ok(Some(EncodedBase{bytes:Arc::new(bytes),store:Some(store),head:Some(head),pin:Some(pin)}));}}
 let selectors=dm_store::PackedRecords::new(store.clone(),SELECTORS)?;let selector_key=selectors.locator_key(input);let selector_witness=store.witness_many(std::slice::from_ref(&selector_key),4096,None)?.pop().ok_or_else(||invalid("declaration selector witness"))?;
 if selector_witness.value_digest.is_none(){let legacy=Store::open(cache_root.join("declaration-base.redb"))?;return Ok(legacy.read_many_bounded(&[Key::new(NAMESPACE,input)],MAX_ENCODED,MAX_ENCODED,None)?.values.pop().flatten().map(|bytes|EncodedBase{bytes:Arc::new(bytes),store:None,head:None,pin:None}));}
 let Some(bytes)=selectors.read_many(&[input.to_owned()],4096,4096,None)?.pop().flatten()else{return Ok(None)};let descriptor:dm_store::QueryResultDescriptor=rmp_serde::from_slice(&bytes).map_err(std::io::Error::other)?;let results=dm_store::QueryResults::new(store.clone(),RESULTS)?;results.validate_descriptor(&descriptor)?;let witness=store.witness_many(&[descriptor.locator()],4096,None)?.pop().ok_or_else(||invalid("declaration head witness"))?;if witness.value_digest.is_none(){return Ok(None);}let stage=store.begin_producer_stage(None)?;if stage.retain_named(&[selector_witness,witness.clone()],None)?!=dm_store::Commit::Applied{return Ok(None);}
 let bytes=results.read_many(&[descriptor.clone()],1024*1024,1024*1024,None)?.pop().flatten().ok_or_else(||invalid("declaration head missing"))?;if descriptor.key()!=format!("head:{:x}",Sha256::digest(&bytes)){return Err(invalid("declaration head identity"));}let head:Head=rmp_serde::from_slice(&bytes).map_err(std::io::Error::other)?;validate(&head,input)?;let mut publisher=dm_store::ScopedRootPublisher::new(store.clone(),SCOPES,scope)?;let pin=publisher.publish(&witness,None)?;Ok(Some(EncodedBase{bytes:Arc::new(bytes),store:Some(store),head:Some(head),pin:Some(pin)}))
}
pub(crate) fn declaration_base_key(items:&[Item],modified:&ModifiedTypes,builtins:&[u8],world:&str,resources:&HashMap<String,u32>,debug:bool)->String {
 declaration_base_key_roots(&[items],modified,builtins,world,resources,debug)
}
pub(crate) fn declaration_base_key_fragments(receipts:&mut Receipts,fragments:&[(usize,Arc<dm_syntax::AstFile>)],modified:&ModifiedTypes,builtins:&[u8],world:&str,resources:&HashMap<String,u32>,debug:bool)->String {
 receipts.key(fragments,modified,builtins,world,resources,debug)
}
pub(super) fn visit_allocation_policies(receipts:&mut Receipts,fragments:&[(usize,Arc<dm_syntax::AstFile>)],modified:&ModifiedTypes,consume:&mut dyn FnMut(&OwnerAllocationPolicy)->Result<(),String>)->Result<(),String>{receipts.visit_allocation(fragments,modified,consume)}
pub(super) fn normalize_fragments(receipts:&mut Receipts,fragments:Vec<(usize,Arc<dm_syntax::AstFile>)>,modified:&ModifiedTypes)->Vec<(usize,Arc<dm_syntax::AstFile>)>{receipts.normalize(fragments,modified)}
pub(super) fn skeleton_fragment_key(receipts:&mut Receipts,fragments:&[(usize,Arc<dm_syntax::AstFile>)],modified:&ModifiedTypes,builtins:&[u8],world:&str,resources:&HashMap<String,u32>,debug:bool)->String{receipts.skeleton_key(fragments,modified,builtins,world,resources,debug)}
fn declaration_base_key_roots(roots:&[&[Item]],modified:&ModifiedTypes,builtins:&[u8],world:&str,resources:&HashMap<String,u32>,debug:bool)->String {
 fn field(hash:&mut Sha256,value:&str){hash.update((value.len() as u64).to_le_bytes());hash.update(value.as_bytes());}
 fn rows(hash:&mut Sha256,items:&[Item],references:&mut Vec<String>){
  for item in items {
   if matches!(item.kind,ItemKind::Proc|ItemKind::Verb){continue;}
   hash.update([item.kind as u8]);field(hash,&item.header);
   if let Some((_,value))=item.header.split_once('=') {
    // Both explicit proc values and qualified statics depend on the overlay.
    // Ambiguous absolute values can denote overridden proc paths as well.
    if value.contains("/proc")||value.contains("/verb")||value.contains("::")||value.trim_start().starts_with('/') {references.push(value.to_owned());}
   }
   rows(hash,&item.children,references);hash.update([255]);
  }
 }
 let mut hash=Sha256::new();hash.update(NAMESPACE);hash.update(env!("DM_EMISSION_FINGERPRINT"));hash.update(Sha256::digest(builtins));field(&mut hash,world);hash.update([u8::from(debug)]);
 let mut references=Vec::new();for items in roots {rows(&mut hash,items,&mut references);}rows(&mut hash,&modified.declarations,&mut references);
 // Implicit classes are allocated in first-observed top-level owner order.
 // Repeated procedures on an existing owner do not change this allocation.
 let mut seen=HashSet::new();
 for item in roots.iter().flat_map(|items|items.iter()).filter(|item|matches!(item.kind,ItemKind::Proc|ItemKind::Verb)) {
  let raw=item.header.split('(').next().unwrap_or("").trim().trim_end_matches('/');
  let owner=raw.rsplit_once("/proc/").or_else(||raw.rsplit_once("/verb/")).or_else(||raw.rsplit_once('/')).map(|(owner,_)|owner).unwrap_or("");
  if !owner.is_empty()&&!matches!(owner,"/proc"|"/verb"|"/world")&&seen.insert(owner){field(&mut hash,owner);}
 }
 // Extract exact absolute names read by declaration expressions. Current
 // provisional proc recipes do not embed final IDs; their targets are resolved
 // by the procedure overlay. Changes to the referenced target are conservative
 // invalidations, unrelated new procedures are not.
 let mut referenced=HashSet::<String>::new();
 for value in &references {
  let bytes=value.as_bytes();let mut i=0;
  while i<bytes.len(){if bytes[i]!=b'/'{i+=1;continue;}let start=i;i+=1;
   while i<bytes.len()&&(bytes[i].is_ascii_alphanumeric()||matches!(bytes[i],b'/'|b'_')){i+=1;}
   referenced.insert(value[start..i].to_owned());
  }
 }
 if !referenced.is_empty() {
  fn observed(items:&[Item],owner:&str,referenced:&HashSet<String>,hash:&mut Sha256){
   for item in items {
    if matches!(item.kind,ItemKind::Proc|ItemKind::Verb){
     let raw=item.header.split('(').next().unwrap_or("").trim();
     let path=if raw.starts_with('/') {raw.to_owned()} else {format!("{owner}/{}",raw.trim_start_matches('/'))};
     let explicit=if raw.starts_with('/') {path.clone()} else {format!("{owner}/{}/{}",if item.kind==ItemKind::Verb{"verb"}else{"proc"},raw.trim_start_matches("proc/").trim_start_matches("verb/"))};
     if referenced.contains(&path)||referenced.contains(&explicit){field(hash,&item.header);let mut ignored=Vec::new();rows(hash,&item.children,&mut ignored);}
    }else{observed(&item.children,if item.kind==ItemKind::Type{item.header.trim()}else{owner},referenced,hash);}
   }
  }
  for items in roots {observed(items,"",&referenced,&mut hash);}
 }
 let mut resources:Vec<_>=resources.iter().collect();resources.sort_by(|a,b|a.0.cmp(b.0));
 for(name,id)in resources{field(&mut hash,name);hash.update(id.to_le_bytes());}
 format!("{:x}",hash.finalize())
}
