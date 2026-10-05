//! Common addressed query-result transport for ordered expansion blocks.
//! The selector owns a compact root; that root owns metadata pages, recorded
//! input roots and immutable text pages in the same transactional Store.
use super::*;
use dm_store::{Commit, Key, QueryResultDescriptor, QueryResultRecord, QueryResults, Store};
const SELECTORS:&str="preprocess-ordered-selectors-v2";
const DIRECTORIES:&str="preprocess-block-directories-v1";
const ALIASES:&str="preprocess-block-scopes-v1";
const ROOTS:&str="preprocess-ordered-roots-v2";
const METADATA:&str="preprocess-ordered-effects-v2";
const LICENSES:&str="preprocess-ordered-licenses-v2";
const PIECES:&str="preprocess-ordered-pieces-v1";
const PAGE:usize=512*1024;
const PAYLOAD:usize=8*1024*1024;

#[derive(Serialize,Deserialize)]
struct StoredBlock { #[serde(default)] effect:Option<[u8;32]>,entry:DiskEntry, pieces:Vec<QueryResultDescriptor>,#[serde(default)] layouts:Vec<output_segments::PieceLayout>, conditionals:Vec<[u8;4]>, #[serde(default)] physical_start:usize,#[serde(default="sensitive")] line_sensitive:bool,source_lines:usize, owner:PathBuf,text_bytes:usize }
fn sensitive()->bool{true}
#[derive(Serialize,Deserialize)]
struct Root {version:u8,compiler:String,family:[u8;32],input:[u8;32],metadata_sha:[u8;32],metadata_len:usize,metadata:Vec<QueryResultDescriptor>,license_sha:[u8;32],license_len:usize,license:Vec<QueryResultDescriptor>}
#[derive(Serialize,Deserialize)]
struct License {#[serde(default)] physical_start:usize,#[serde(default="sensitive")] line_sensitive:bool,source_digest:[u8;32],source_len:usize,input_digest:[u8;32],#[serde(default)] direct_macro_dependencies:Option<Vec<String>>,macro_dependencies:Option<Vec<String>>,dependencies:BTreeMap<PathBuf,[u8;32]>,#[serde(default)] tree:Option<QueryResultDescriptor>,#[serde(default)] recipes:Option<QueryResultDescriptor>}
impl License{
    fn take(entry:&mut DiskEntry)->Self{Self{physical_start:0,line_sensitive:true,source_digest:std::mem::take(&mut entry.source_digest),source_len:std::mem::take(&mut entry.source_len),input_digest:std::mem::take(&mut entry.input_digest),direct_macro_dependencies:entry.direct_macro_dependencies.take(),macro_dependencies:entry.macro_dependencies.take(),dependencies:std::mem::take(&mut entry.dependencies),tree:None,recipes:entry.recipe_transport.take()}}
    fn restore(self,entry:&mut DiskEntry){entry.source_digest=self.source_digest;entry.source_len=self.source_len;entry.input_digest=self.input_digest;entry.macro_dependencies=self.macro_dependencies;entry.direct_macro_dependencies=self.direct_macro_dependencies;entry.dependencies=self.dependencies;entry.recipe_transport=self.recipes;}
}
fn selector(family:[u8;32])->Key{
    let mut hash=Sha256::new();hash.update(cache_compiler_fingerprint());hash.update(family);
    Key::new(SELECTORS,format!("{:x}",hash.finalize()))
}
// This capability is issued only by the actual complete writer or verified reader.
// It licenses exact StoredBlock bytes, not the partial semantic `effect` digest.
pub(super) const METADATA_RECEIPT_BYTES:usize=16*1024;
// Optional carry observation: stream each recipe separately into a bounded
// digest. No accumulated vector of transitive source maps is retained.
fn stamp_part<T:Serialize>(value:&T,remaining:&mut usize)->Option<[u8;32]>{
 struct Sink{hash:Sha256,bytes:usize,limit:usize}
 impl std::io::Write for Sink{
  fn write(&mut self,bytes:&[u8])->std::io::Result<usize>{let next=self.bytes.checked_add(bytes.len()).filter(|next|*next<=self.limit).ok_or_else(||std::io::Error::new(std::io::ErrorKind::InvalidInput,"optional source stamp bound"))?;self.hash.update(bytes);self.bytes=next;Ok(bytes.len())}
  fn flush(&mut self)->std::io::Result<()>{Ok(())}
 }
 let mut sink=Sink{hash:Sha256::new(),bytes:0,limit:*remaining};
 // This serializer performs no source/store reads. Failure only omits this
 // optional accelerator; mandatory current publication remains unchanged.
 serde_json::to_writer(&mut sink,value).ok()?;*remaining-=sink.bytes;
 Some(sink.hash.finalize().into())
}
fn source_stamp(result:&ordered_blocks::BlockResult)->Option<[u8;32]>{
 let mut remaining=PUBLICATION_BYTES;let mut entry=DiskEntry::from(&result.receipt);entry.output_text.clear();entry.recipe_transport=None;
 if let Some(node)=&result.receipt.dependency_node{entry.dependencies=node.flatten(&result.project,MAX_CACHED_PATHS)?;}
 let conditionals=result.conditionals.iter().map(|c|[c.parent_active as u8,c.branch_taken as u8,c.active as u8,c.else_seen as u8]).collect::<Vec<_>>();
 let base=stamp_part(&(entry,&result.owner,&result.project,result.effect,conditionals,result.source_lines,result.physical_start,result.line_sensitive),&mut remaining)?;
 let mut hash=Sha256::new();hash.update(b"ordered-current-source-observation-v1");hash.update(base);hash.update((result.receipt.child_recipes.len()as u64).to_le_bytes());
 for row in result.receipt.child_recipes.iter(){
  let reads=row.result.current();let sources=reads.flatten(&result.project,MAX_CACHED_PATHS)?;
  let digest=stamp_part(&(&row.path,&row.writes,&row.directories,row.result.effect,sources,row.result.license()),&mut remaining)?;
  hash.update(digest);
 }
 Some(hash.finalize().into())
}
pub(super) struct MetadataReceipt{store:Store,_pin:dm_store::RootPin,sha:[u8;32],len:usize,family:[u8;32],source_stamp:Option<[u8;32]>,block:QueryResultDescriptor,block_witness:dm_store::ReadWitness,pages:Vec<QueryResultDescriptor>,witnesses:Vec<dm_store::ReadWitness>}
impl MetadataReceipt{
 fn new(store:&Store,pin:&dm_store::RootPin,sha:[u8;32],len:usize,family:[u8;32],source_stamp:Option<[u8;32]>,block:QueryResultDescriptor,pages:Vec<QueryResultDescriptor>,expected:Option<Vec<dm_store::ReadWitness>>)->Result<Option<Arc<Self>>,String>{
  let keys=pages.iter().map(QueryResultDescriptor::locator).collect::<Vec<_>>();
  let witnesses=store.witness_many(&keys,64*1024,None).map_err(|error|error.to_string())?;
  if expected.as_ref().is_some_and(|saved|saved.len()!=witnesses.len()||saved.iter().zip(&witnesses).any(|(old,current)|old.key!=current.key||old.value_digest!=current.value_digest)){return Err("ordered metadata receipt observation changed".into());}
  if witnesses.iter().any(|row|row.value_digest.is_none()){return Err("ordered metadata receipt missing page".into());}
  let block_witness=store.witness_many(&[block.locator()],4096,None).map_err(|e|e.to_string())?.pop().filter(|row|row.value_digest.is_some()).ok_or("ordered block receipt root missing")?;
  let bytes=std::mem::size_of::<Self>()+pin.retained_bytes()+block.key().len()+block.locator().name.len()+block_witness.key.namespace.capacity()+block_witness.key.name.capacity()+block_witness.value_digest.as_ref().map_or(0,String::capacity)+512+pages.capacity()*std::mem::size_of::<QueryResultDescriptor>()+pages.iter().map(|page|page.key().len()+page.locator().name.len()+512).sum::<usize>()+witnesses.capacity()*std::mem::size_of::<dm_store::ReadWitness>()+witnesses.iter().map(|row|row.key.namespace.capacity()+row.key.name.capacity()+row.value_digest.as_ref().map_or(0,String::capacity)).sum::<usize>()+1024;
  Ok((bytes<=METADATA_RECEIPT_BYTES).then(||Arc::new(Self{store:store.clone(),_pin:pin.clone(),sha,len,family,source_stamp,block,block_witness,pages,witnesses})))
 }
}
pub(super) struct PublishedRoots {pub descriptors:Vec<QueryResultDescriptor>,pub pin:dm_store::RootPin}
fn publisher(store:&Store,project:&Path,family:[u8;32])->Result<dm_store::ScopedRootPublisher,String>{let scope=format!("{}:{:x}",project.to_string_lossy(),Sha256::digest(family));dm_store::ScopedRootPublisher::new(store.clone(),ALIASES,&scope).map_err(|e|e.to_string())}
fn retain(store:&Store,stage:&dm_store::ProducerStage,keys:&[Key])->Result<(),PublicationError>{for keys in keys.chunks(256){let witnesses=store.witness_many(keys,1024*1024,None).map_err(|e|e.to_string())?;match stage.retain_named(&witnesses,None).map_err(PublicationError::from)?{Commit::Applied=>{},Commit::Conflict=>return Err("ordered child retention conflict".into())}}Ok(())}
type MintedMetadata=(Arc<std::sync::Mutex<Option<Arc<MetadataReceipt>>>>,[u8;32],usize,[u8;32],Option<[u8;32]>,QueryResultDescriptor,Vec<QueryResultDescriptor>);
pub(super) struct PendingRoots{pub descriptors:Vec<QueryResultDescriptor>,stage:dm_store::ProducerStage,witness:dm_store::ReadWitness,publisher:Option<dm_store::ScopedRootPublisher>,minted:Vec<MintedMetadata>}
impl PendingRoots{
 pub fn retained_bytes(&self)->usize{self.stage.retained_bytes()+self.publisher.as_ref().map_or(0,dm_store::ScopedRootPublisher::retained_bytes)+self.minted.iter().map(|(_,_,_,_,_,_,pages)|pages.len()*1024).sum::<usize>()}
 /// A transition already owns its leaf root. No independent block alias or
 /// reader pin is required for this local producer-to-parent handoff.
 pub fn transfer(self,store:&Store,parent:&dm_store::ProducerStage)->Result<Vec<QueryResultDescriptor>,String>{
  let keys=self.descriptors.iter().map(QueryResultDescriptor::locator).collect::<Vec<_>>();retain(store,parent,&keys)?;
  self.stage.mark_complete_packed_members(None).map_err(|e|e.to_string())?;Ok(self.descriptors)
 }
}
pub(super) fn publish(store:&Store,family:[u8;32],results:&[Arc<ordered_blocks::BlockResult>])->Result<PublishedRoots,String>{
 let pending=prepare(store,family,results)?;finish_many(store,vec![pending])?.pop().ok_or("ordered publication missing".into())
}
/// This complete source root was issued to the same immutable BlockResult by
/// its successful writer/reader. Every receipt-changing clone clears metadata.
pub(super) fn carry_block(store:&Store,family:[u8;32],result:&ordered_blocks::BlockResult,parent:&dm_store::ProducerStage)->Result<Option<QueryResultDescriptor>,PublicationError>{
 let source=result.metadata.lock().map_err(|_|"ordered metadata receipt poisoned")?.clone();
 let Some(source)=source.filter(|row|row.store.same_store(store)&&row.family==family)else{return Ok(None);};
 let Some(stamp)=source_stamp(result)else{return Ok(None);};
 if source.source_stamp!=Some(stamp){return Ok(None);}
 if parent.retain_named(std::slice::from_ref(&source.block_witness),None).map_err(PublicationError::from)?!=Commit::Applied{return Err("owned ordered block handoff conflict".into());}
 Ok(Some(source.block.clone()))
}
pub(super) fn prepare_roots_into(store:&Store,family:[u8;32],results:&[Arc<ordered_blocks::BlockResult>],stage:&dm_store::ProducerStage)->Result<Vec<QueryResultDescriptor>,PublicationError>{let(roots,_)=build_roots_into(store,family,results,stage)?;Ok(roots)}
fn build_roots_into(store:&Store,family:[u8;32],results:&[Arc<ordered_blocks::BlockResult>],stage:&dm_store::ProducerStage)->Result<(Vec<QueryResultDescriptor>,Vec<MintedMetadata>),PublicationError>{
 if results.is_empty()||results.len()>2{return Err("ordered variant bound".into());}
    let mut roots=Vec::new();let mut minted=Vec::new();
    for result in results{
        let prior=result.metadata.lock().map_err(|_|"ordered metadata receipt poisoned")?.clone().filter(|receipt|receipt.store.same_store(store));
        // A pinned complete metadata page already owns its exact emitted piece closure.
        // Reusing it needs no text publication or regenerated layout inventory.
        let published=if prior.is_none(){Some(piece_publication::publish_into(store,result,&stage)?)}else{None};
        let mut entry=DiskEntry::from(&result.receipt);
        let (recipes,_recipe_keys)=child_results_disk::publish_owned(store,&result.receipt.child_recipes,&result.project,&stage)?;entry.recipe_transport=recipes;
        if let Some(node)=&result.receipt.dependency_node{entry.dependencies=node.flatten(&result.project,MAX_CACHED_PATHS).ok_or("current ordered readset exceeds publication bound")?;}
        let tree=match result.receipt.dependency_node.as_ref(){Some(node)=>Some(readset_transport::publish_owned(store,node,&result.project,stage)?),None=>None};
        let saved=if tree.is_some(){Some(std::mem::take(&mut entry.dependencies))}else{None};
        let input=query_results::input_root_into(store,&result.owner,&entry,&stage)?;
        if let Some(dependencies)=saved{entry.dependencies=dependencies;}
        let mut license=License::take(&mut entry);license.physical_start=result.physical_start;license.line_sensitive=result.line_sensitive;license.tree=tree.clone();
        let license_bytes=serde_json::to_vec(&license).map_err(|e|e.to_string())?;
        if license_bytes.len()>PUBLICATION_BYTES{return Err("ordered license exceeds2MiB".into());}
        let license_sha:[u8;32]=Sha256::digest(&license_bytes).into();
        let mut license_children=vec![input.clone()];if let Some(tree)=&license.tree{license_children.push(tree.locator());}
        if let Some(recipe)=&license.recipes{license_children.push(recipe.locator());}
        let license_rows=license_bytes.chunks(PAGE).enumerate().map(|(ordinal,payload)|QueryResultRecord{key:format!("{:x}:{ordinal}",Sha256::digest(&license_bytes)),payload:payload.to_vec(),dependencies:license_children.clone()}).collect::<Vec<_>>();
        let licensed=QueryResults::new(store.clone(),LICENSES).map_err(|e|e.to_string())?.publish_owned(&license_rows,stage,None).map_err(PublicationError::from)?;
        let (digest,metadata_len,addressed)=if let Some(prior)=prior{
            let children=prior.pages.iter().map(QueryResultDescriptor::locator).collect::<Vec<_>>();
            let observed=store.witness_many(&children,64*1024,None).map_err(|error|error.to_string())?;
            if observed.len()!=prior.witnesses.len()||observed.iter().zip(&prior.witnesses).any(|(current,saved)|current.key!=saved.key||current.value_digest!=saved.value_digest){return Err("ordered metadata receipt source changed".into());}
            match stage.retain_named(&observed,None).map_err(PublicationError::from)?{Commit::Applied=>{},Commit::Conflict=>return Err("ordered metadata receipt retention conflict".into())}
            (prior.sha,prior.len,prior.pages.clone())
        }else{
            let published=published.as_ref().ok_or("ordered piece publication absent")?;
            let piece_descriptors=published.descriptors.clone();
        let block=StoredBlock{effect:result.effect.or_else(||result.receipt.effect_identity(Some(&result.pieces))),entry,layouts:published.layouts.clone(),pieces:piece_descriptors.clone(),conditionals:result.conditionals.iter().map(|c|[c.parent_active as u8,c.branch_taken as u8,c.active as u8,c.else_seen as u8]).collect(),source_lines:result.source_lines,physical_start:0,line_sensitive:false,owner:result.owner.clone(),text_bytes:published.bytes};
        let metadata=serde_json::to_vec(&block).map_err(|e|e.to_string())?;
        if metadata.len()>PUBLICATION_BYTES{return Err("ordered block metadata exceeds2MiB".into());}
        let digest:[u8;32]=Sha256::digest(&metadata).into();
        // Effects own only emitted payloads. Current input authority resides in
        // the independent license envelope, so byte-only input changes do not
        // change the immutable semantic effect identity.
        let children=piece_descriptors.iter().map(QueryResultDescriptor::locator).collect::<Vec<_>>();
        // Chunk metadata too; no whole-project expansion is serialized here.
        let metadata_rows=metadata.chunks(PAGE).enumerate().map(|(ordinal,payload)|QueryResultRecord{key:format!("{:x}:{ordinal}",Sha256::digest(&metadata)),payload:payload.to_vec(),dependencies:children.clone()}).collect::<Vec<_>>();
        let addressed=QueryResults::new(store.clone(),METADATA).map_err(|e|e.to_string())?.publish_owned(&metadata_rows,stage,None).map_err(PublicationError::from)?;

            (digest,metadata.len(),addressed)
        };
        let metadata_pages=addressed.clone();
        let root=Root{version:2,compiler:cache_compiler_fingerprint(),family,input:result.receipt.input_digest,metadata_sha:digest,metadata_len,metadata:addressed,license_sha,license_len:license_bytes.len(),license:licensed};
        let dependencies=root.metadata.iter().chain(&root.license).map(QueryResultDescriptor::locator).collect();
        let payload=serde_json::to_vec(&root).map_err(|e|e.to_string())?;
        let record=QueryResultRecord{key:format!("{:x}:{:x}:{:x}",Sha256::digest(family),Sha256::digest(root.input),Sha256::digest(&payload)),payload,dependencies};
        let issued=QueryResults::new(store.clone(),ROOTS).map_err(|e|e.to_string())?.publish_owned(&[record],stage,None).map_err(PublicationError::from)?.pop().ok_or("ordered root publication absent")?;minted.push((result.metadata.clone(),digest,metadata_len,family,source_stamp(result),issued.clone(),metadata_pages));roots.push(issued);
    }
    Ok((roots,minted))
}
pub(super) fn prepare(store:&Store,family:[u8;32],results:&[Arc<ordered_blocks::BlockResult>])->Result<PendingRoots,String>{
    if results.is_empty()||results.len()>2{return Err("ordered variant bound".into());}
    let stage=store.begin_producer_stage(None).map_err(|e|e.to_string())?;
    let(roots,minted)=build_roots_into(store,family,results,&stage)?;
    let payload=serde_json::to_vec(&roots).map_err(|e|e.to_string())?;if payload.len()>32*1024{return Err("ordered directory bound".into());}
    let name=format!("{:x}",Sha256::digest(&payload));let packed=dm_store::PackedRecords::new(store.clone(),DIRECTORIES).map_err(|e|e.to_string())?;let key=packed.locator_key(&name);
    let edges=BTreeMap::from([(key.clone(),roots.iter().map(QueryResultDescriptor::locator).collect())]);
    match packed.write_many_owned(&[(name,payload)],&edges,&stage,None).map_err(|e|e.to_string())?{Commit::Applied=>{},Commit::Conflict=>return Err("ordered directory conflict".into())}
    let batch=store.read_many_bounded(&[key],4096,4096,None).map_err(|e|e.to_string())?;let witness=batch.witnesses.first().ok_or("ordered directory witness missing")?;
    Ok(PendingRoots{descriptors:roots,stage,witness:witness.clone(),publisher:Some(publisher(store,&results[0].project,family)?),minted})
}
/// Scoped aliases publish together, while each local stage still owns its full
/// child closure. The returned shared pin window survives every escaped receipt.
pub(super) fn finish_many(store:&Store,mut pending:Vec<PendingRoots>)->Result<Vec<PublishedRoots>,String>{
 if pending.is_empty(){return Ok(Vec::new());}
 let witnesses=pending.iter().map(|row|row.witness.clone()).collect::<Vec<_>>();
 let mut publishers=pending.iter_mut().map(|row|row.publisher.take().expect("pending publisher")).collect::<Vec<_>>();
 let pins=dm_store::ScopedRootPublisher::publish_many(&mut publishers,&witnesses,None).map_err(|e|e.to_string())?;
 let mut output=Vec::with_capacity(pending.len());
 for(row,pin)in pending.into_iter().zip(pins){
  row.stage.mark_complete_packed_members(None).map_err(|e|e.to_string())?;
  for(slot,sha,len,family,stamp,block,pages)in row.minted{if let Some(receipt)=MetadataReceipt::new(store,&pin,sha,len,family,stamp,block,pages,None)?{*slot.lock().map_err(|_|"ordered metadata receipt poisoned")?=Some(receipt);}}
  output.push(PublishedRoots{descriptors:row.descriptors,pin});
 }
 Ok(output)
}

/// Read only compact metadata first. Text payloads hydrate after current source,
/// macro and conditional licenses have accepted this candidate.
pub(super) fn read(store:&Store,family:[u8;32],project:&Path)->Result<Vec<ordered_blocks::BlockResult>,String>{
    if let Some(pin)=publisher(store,project,family)?.pin_current(None).map_err(|e|e.to_string())?{
      let packed=dm_store::PackedRecords::new(store.clone(),DIRECTORIES).map_err(|e|e.to_string())?;if packed.locator_key(&pin.root().name)!=*pin.root(){return Err("ordered directory namespace mismatch".into());}
      let bytes=packed.read_many(&[pin.root().name.clone()],32*1024,32*1024,None).map_err(|e|e.to_string())?.pop().flatten().ok_or("ordered directory missing")?;if pin.root().name!=format!("{:x}",Sha256::digest(&bytes)){return Err("ordered directory address mismatch".into());}
      let descriptors:Vec<QueryResultDescriptor>=serde_json::from_slice(&bytes).map_err(|e|e.to_string())?;if let Some(rows)=read_descriptors_inner(store,family,&descriptors,project,Some(&pin),true)? {return Ok(rows);}
    }
    let mut values=store.read_many_bounded(&[selector(family)],32*1024,32*1024,None).map_err(|e|e.to_string())?.values;
    let Some(bytes)=values.pop().flatten() else{return Ok(Vec::new());};
    let descriptors:Vec<QueryResultDescriptor>=serde_json::from_slice(&bytes).map_err(|e|e.to_string())?;
    if descriptors.len()>2{return Err("ordered selector variant bound".into());}
    read_descriptors(store,family,&descriptors,project,None)
}
pub(super) fn read_descriptors(store:&Store,family:[u8;32],descriptors:&[QueryResultDescriptor],project:&Path,parent_pin:Option<&dm_store::RootPin>)->Result<Vec<ordered_blocks::BlockResult>,String>{
    read_descriptors_inner(store,family,descriptors,project,parent_pin,false)?.ok_or_else(||"ordered compiler identity mismatch".into())
}
fn read_descriptors_inner(store:&Store,family:[u8;32],descriptors:&[QueryResultDescriptor],project:&Path,parent_pin:Option<&dm_store::RootPin>,allow_old_compiler:bool)->Result<Option<Vec<ordered_blocks::BlockResult>>,String>{
    if descriptors.len()>2{return Err("ordered descriptor variant bound".into());}
    let pins=if let Some(pin)=parent_pin{vec![pin.clone();descriptors.len()]}else{
        let mut pins=Vec::with_capacity(descriptors.len());for descriptor in descriptors{let batch=store.read_many_bounded(&[descriptor.locator()],4096,4096,None).map_err(|e|e.to_string())?;let witness=batch.witnesses.first().ok_or("ordered root witness missing")?;pins.push(store.pin_named_root(witness,None).map_err(|e|e.to_string())?);}pins
    };
    let roots=QueryResults::new(store.clone(),ROOTS).map_err(|e|e.to_string())?.read_many(&descriptors,32*1024,64*1024,None).map_err(|e|e.to_string())?;
    let mut output=Vec::new();
    for ((descriptor,bytes),pin) in descriptors.iter().zip(roots).zip(pins){let bytes=bytes.ok_or("ordered root missing")?;let root:Root=serde_json::from_slice(&bytes).map_err(|e|e.to_string())?;
        if descriptor.key()!=format!("{:x}:{:x}:{:x}",Sha256::digest(family),Sha256::digest(root.input),Sha256::digest(&bytes)){return Err("ordered addressed root mismatch".into());}
        // Only the authenticated alias from another compiler generation is an
        // optional candidate. Same-generation shape, source and I/O failures
        // retain their exact rejection path; no old payload is admitted.
        if allow_old_compiler && root.compiler!=cache_compiler_fingerprint(){
            if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE ordered alias compiler mismatch; trying current selector: stored={} current={}",root.compiler,cache_compiler_fingerprint());}
            return Ok(None);
        }
        if root.version!=2||root.compiler!=cache_compiler_fingerprint()||root.family!=family||root.metadata_len>PUBLICATION_BYTES||root.metadata.len()!=root.metadata_len.div_ceil(PAGE)||root.license_len>PUBLICATION_BYTES||root.license.len()!=root.license_len.div_ceil(PAGE){return Err("ordered root identity or shape mismatch".into());}
        if root.metadata.iter().enumerate().any(|(ordinal,descriptor)|descriptor.key()!=format!("{}:{ordinal}",root.metadata_sha.iter().map(|byte|format!("{byte:02x}")).collect::<String>())){return Err("ordered metadata address mismatch".into());}
        let metadata_keys=root.metadata.iter().map(QueryResultDescriptor::locator).collect::<Vec<_>>();
        let metadata_witnesses=store.witness_many(&metadata_keys,64*1024,None).map_err(|error|error.to_string())?;
        let parts=QueryResults::new(store.clone(),METADATA).map_err(|e|e.to_string())?.read_many(&root.metadata,PAGE,PUBLICATION_BYTES,None).map_err(|e|e.to_string())?;
        let mut metadata=Vec::with_capacity(root.metadata_len);
        for(ordinal,part)in parts.into_iter().enumerate(){let part=part.ok_or("ordered metadata missing")?;if part.len()!=(root.metadata_len-ordinal*PAGE).min(PAGE){return Err("ordered metadata extent mismatch".into());}metadata.extend(part);}
        if Sha256::digest(&metadata).as_slice()!=root.metadata_sha{return Err("ordered metadata digest mismatch".into());}
        let mut block:StoredBlock=serde_json::from_slice(&metadata).map_err(|e|e.to_string())?;
        if block.physical_start!=0||block.line_sensitive||block.entry.source_digest!=[0;32]||block.entry.source_len!=0||block.entry.input_digest!=[0;32]||block.entry.macro_dependencies.is_some()||block.entry.direct_macro_dependencies.is_some()||!block.entry.dependencies.is_empty()||block.entry.recipe_transport.is_some(){return Err("ordered effects contain input authority".into());}
        if root.license.iter().enumerate().any(|(ordinal,descriptor)|descriptor.key()!=format!("{}:{ordinal}",root.license_sha.iter().map(|byte|format!("{byte:02x}")).collect::<String>())){return Err("ordered license address mismatch".into());}
        let license_parts=QueryResults::new(store.clone(),LICENSES).map_err(|e|e.to_string())?.read_many(&root.license,PAGE,PUBLICATION_BYTES,None).map_err(|e|e.to_string())?;
        let mut license_bytes=Vec::with_capacity(root.license_len);
        for(ordinal,part)in license_parts.into_iter().enumerate(){let part=part.ok_or("ordered license missing")?;if part.len()!=(root.license_len-ordinal*PAGE).min(PAGE){return Err("ordered license extent mismatch".into());}license_bytes.extend(part);}
        if Sha256::digest(&license_bytes).as_slice()!=root.license_sha{return Err("ordered license digest mismatch".into());}
        let license:License=serde_json::from_slice(&license_bytes).map_err(|e|e.to_string())?;
        let tree=license.tree.as_ref().map(|tree|readset_transport::read(store,tree,project)).transpose()?;
        block.physical_start=license.physical_start;block.line_sensitive=license.line_sensitive;license.restore(&mut block.entry);
        if tree.as_ref().is_some_and(|tree|tree.flatten(project,MAX_CACHED_PATHS).as_ref()!=Some(&block.entry.dependencies)){return Err("restored readset disagrees with recorded closure".into());}
        if block.text_bytes>PAYLOAD||block.source_lines>64*1024||block.pieces.len()>block.text_bytes{return Err("ordered payload extent bound".into());}
        if block.entry.input_digest!=root.input||!block.entry.output_text.is_empty()||!block.entry.origins.valid()||block.entry.dependencies.len()>MAX_CACHED_PATHS||block.entry.units.len()>MAX_CACHED_ORIGINS||block.pieces.len()>1022||block.conditionals.len()>1024||block.conditionals.iter().flatten().any(|flag|*flag>1){return Err("ordered block shape mismatch".into());}
        if !block.layouts.is_empty(){if block.layouts.len()!=block.pieces.len()||block.layouts.iter().map(|layout|layout.len).sum::<usize>()!=block.text_bytes||block.layouts.iter().zip(&block.pieces).any(|(layout,descriptor)|!layout.valid()||layout.len>PAGE||layout.digest!=*descriptor.digest().as_bytes()){return Err("ordered piece layout mismatch".into());}}
        let mut receipt=CachedUnit::from(block.entry);receipt.dependency_node=tree;receipt.recipe_project=project.to_path_buf();
        if let Some(recipe)=&receipt.recipe_transport{let(recipes,node)=child_results_disk::read(store,recipe,project,&receipt.dependencies)?;receipt.child_recipes=recipes;receipt.dependency_node=Some(node);}
        if !receipt.valid_emissions()||receipt.output_extent!=block.text_bytes||receipt.units.len()!=receipt.unit_digests.len()||receipt.units.len()!=receipt.unit_parents.len()||!receipt.unit_parents.iter().enumerate().all(|(index,parent)|parent.is_none_or(|parent|parent>index&&parent<receipt.units.len())){return Err("ordered child inventory mismatch".into());}
        if receipt.effect_identity(None)!=block.effect{return Err("ordered canonical effect receipt mismatch".into());}
        let mut current=ordered_blocks::BlockResult{metadata:Default::default(),segments:Vec::new(),effect:block.effect,receipt,pin:Some(pin),layouts:block.layouts,pieces:Vec::new(),project:project.to_path_buf(),deferred_bytes:block.text_bytes,backing:block.pieces,owner:block.owner,conditionals:block.conditionals.iter().map(|c|Conditional{parent_active:c[0]!=0,branch_taken:c[1]!=0,active:c[2]!=0,else_seen:c[3]!=0}).collect(),source_lines:block.source_lines,physical_start:block.physical_start,line_sensitive:block.line_sensitive,charge:0};
        let metadata_receipt=MetadataReceipt::new(store,current.pin.as_ref().ok_or("ordered source pin missing")?,root.metadata_sha,root.metadata_len,family,source_stamp(&current),descriptor.clone(),root.metadata.clone(),Some(metadata_witnesses))?;current.metadata=Arc::new(std::sync::Mutex::new(metadata_receipt));output.push(current);
    }
    Ok(Some(output))
}
pub(super) fn hydrate(store:&Store,result:&ordered_blocks::BlockResult)->Result<Vec<Arc<str>>,String>{
    let parts=QueryResults::new(store.clone(),PIECES).map_err(|e|e.to_string())?.read_many(&result.backing,PAGE,PAYLOAD,None).map_err(|e|e.to_string())?;
    let mut output=Vec::new();let mut writer=ExpansionWriter::default();
    for (descriptor,part) in result.backing.iter().zip(parts){let bytes=part.ok_or("ordered text piece missing")?;if descriptor.key()!=format!("{:x}",Sha256::digest(&bytes)){return Err("ordered text address mismatch".into());}let text=String::from_utf8(bytes).map_err(|e|e.to_string())?;let text:Arc<str>=Arc::from(text);writer.push_shared(Arc::clone(&text));output.push(text);}
    if writer.len()!=result.deferred_bytes{return Err("ordered payload extent mismatch".into());}
    for((unit,digest),valid)in result.receipt.units.iter().zip(&result.receipt.unit_digests).zip(&result.receipt.unit_flat_validity){if !valid{continue;}if unit.output_span.start>unit.output_span.end||unit.output_span.end>writer.len()||writer.digest(unit.output_span.start,unit.output_span.end)?!=*digest{return Err("ordered child text receipt mismatch".into());}}
    Ok(output)
}
