//! Common addressed query-result transport for ordered expansion blocks.
//! The selector owns a compact root; that root owns metadata pages, recorded
//! input roots and immutable text pages in the same transactional Store.
use super::*;
use dm_store::{Change, Commit, Key, QueryResultDescriptor, QueryResultRecord, QueryResults, Store};
const SELECTORS:&str="preprocess-ordered-selectors-v2";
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
pub(super) fn publish(store:&Store,family:[u8;32],results:&[Arc<ordered_blocks::BlockResult>])->Result<Vec<QueryResultDescriptor>,String>{
    let mut roots=Vec::new();
    for result in results{
        let hydrated;
        let result=if !result.pieces.is_empty()||result.backing.is_empty(){result.as_ref()}else{
            let mut value=(**result).clone();value.pieces=hydrate(store,result)?;value.backing.clear();value.deferred_bytes=0;hydrated=value;&hydrated
        };
        let pieces=QueryResults::new(store.clone(),PIECES).map_err(|e|e.to_string())?;
        let mut descriptors=BTreeMap::new();let mut ordered=Vec::new();let mut layouts=BTreeMap::new();
        let mut pending=BTreeMap::<String,Vec<u8>>::new();let mut bytes=0usize;
        let flush=|pending:&mut BTreeMap<String,Vec<u8>>,descriptors:&mut BTreeMap<String,QueryResultDescriptor>|->Result<(),String>{
            let rows=pending.iter().map(|(key,payload)|QueryResultRecord{key:key.clone(),payload:payload.clone(),dependencies:Vec::new()}).collect::<Vec<_>>();
            for descriptor in pieces.publish(&rows,None).map_err(|e|e.to_string())?{descriptors.insert(descriptor.key().to_owned(),descriptor);}
            pending.clear();Ok(())
        };
        let mut emit=|part:&[u8]|->Result<(),String>{
            let layout=output_segments::PieceLayout::from_text(std::str::from_utf8(part).map_err(|e|e.to_string())?);let key=layout.digest.iter().map(|byte|format!("{byte:02x}")).collect::<String>();layouts.entry(key.clone()).or_insert(layout);ordered.push(key.clone());
            if descriptors.contains_key(&key)||pending.contains_key(&key){return Ok(());}
            if bytes.saturating_add(part.len())>2*1024*1024{flush(&mut pending,&mut descriptors)?;bytes=0;}
            bytes+=part.len();pending.insert(key,part.to_vec());
            Ok(())
        };
        // Canonical pages span writer-piece boundaries. A prior cache hit may
        // alter Arc segmentation, but must not alter semantic result identity.
        let mut page=Vec::with_capacity(PAGE);let mut total=0usize;
        for piece in &result.pieces{let mut remaining=piece.as_bytes();total=total.saturating_add(remaining.len());if total>PAYLOAD{return Err("ordered payload exceeds8MiB".into());}
            while !remaining.is_empty(){let take=(PAGE-page.len()).min(remaining.len());page.extend_from_slice(&remaining[..take]);remaining=&remaining[take..];if page.len()==PAGE{
                let split=match std::str::from_utf8(&page){Ok(_)=>page.len(),Err(error) if error.error_len().is_none()=>error.valid_up_to(),Err(error)=>return Err(error.to_string())};
                emit(&page[..split])?;let trailing=page.len()-split;page.copy_within(split..,0);page.truncate(trailing);
            }}
        }
        if !page.is_empty(){emit(&page)?;}
        drop(emit);
        if !pending.is_empty(){flush(&mut pending,&mut descriptors)?;}
        if ordered.len()>1022{return Err("ordered block piece fanout exceeds bound".into());}
        let piece_descriptors=ordered.iter().map(|key|descriptors[key].clone()).collect::<Vec<_>>();
        let mut entry=DiskEntry::from(&result.receipt);
        entry.recipe_transport=child_results_disk::publish(store,&result.receipt.child_recipes,&result.project)?;
        if let Some(node)=&result.receipt.dependency_node{entry.dependencies=node.flatten(&result.project,MAX_CACHED_PATHS).ok_or("current ordered readset exceeds publication bound")?;}
        let tree=match result.receipt.dependency_node.as_ref(){Some(node)=>Some(readset_transport::publish(store,node,&result.project)?),None=>None};
        let saved=if tree.is_some(){Some(std::mem::take(&mut entry.dependencies))}else{None};
        let input=query_results::input_root(store,&result.owner,&entry)?;
        if let Some(dependencies)=saved{entry.dependencies=dependencies;}
        let mut license=License::take(&mut entry);license.physical_start=result.physical_start;license.line_sensitive=result.line_sensitive;license.tree=tree.as_ref().map(|lease|lease.descriptor.clone());
        let license_bytes=serde_json::to_vec(&license).map_err(|e|e.to_string())?;
        if license_bytes.len()>PUBLICATION_BYTES{return Err("ordered license exceeds2MiB".into());}
        let license_sha:[u8;32]=Sha256::digest(&license_bytes).into();
        let mut license_children=vec![input.clone()];if let Some(tree)=&license.tree{license_children.push(tree.locator());}
        if let Some(recipe)=&license.recipes{license_children.push(recipe.locator());}
        let license_rows=license_bytes.chunks(PAGE).enumerate().map(|(ordinal,payload)|QueryResultRecord{key:format!("{:x}:{ordinal}",Sha256::digest(&license_bytes)),payload:payload.to_vec(),dependencies:license_children.clone()}).collect::<Vec<_>>();
        let licensed=QueryResults::new(store.clone(),LICENSES).map_err(|e|e.to_string())?.publish(&license_rows,None).map_err(|e|e.to_string())?;
        if let Some(lease)=tree{lease.parent_published()?;}
        let block=StoredBlock{effect:result.effect.or_else(||result.receipt.effect_identity(Some(&result.pieces))),entry,layouts:ordered.iter().map(|key|layouts[key].clone()).collect(),pieces:piece_descriptors.clone(),conditionals:result.conditionals.iter().map(|c|[c.parent_active as u8,c.branch_taken as u8,c.active as u8,c.else_seen as u8]).collect(),source_lines:result.source_lines,physical_start:0,line_sensitive:false,owner:result.owner.clone(),text_bytes:result.pieces.iter().map(|piece|piece.len()).sum()};
        let metadata=serde_json::to_vec(&block).map_err(|e|e.to_string())?;
        if metadata.len()>PUBLICATION_BYTES{return Err("ordered block metadata exceeds2MiB".into());}
        let digest:[u8;32]=Sha256::digest(&metadata).into();
        // Effects own only emitted payloads. Current input authority resides in
        // the independent license envelope, so byte-only input changes do not
        // change the immutable semantic effect identity.
        let children=piece_descriptors.iter().map(QueryResultDescriptor::locator).collect::<Vec<_>>();
        // Chunk metadata too; no whole-project expansion is serialized here.
        let metadata_rows=metadata.chunks(PAGE).enumerate().map(|(ordinal,payload)|QueryResultRecord{key:format!("{:x}:{ordinal}",Sha256::digest(&metadata)),payload:payload.to_vec(),dependencies:children.clone()}).collect::<Vec<_>>();
        let addressed=QueryResults::new(store.clone(),METADATA).map_err(|e|e.to_string())?.publish(&metadata_rows,None).map_err(|e|e.to_string())?;
        let root=Root{version:2,compiler:cache_compiler_fingerprint(),family,input:result.receipt.input_digest,metadata_sha:digest,metadata_len:metadata.len(),metadata:addressed,license_sha,license_len:license_bytes.len(),license:licensed};
        let dependencies=root.metadata.iter().chain(&root.license).map(QueryResultDescriptor::locator).collect();
        let payload=serde_json::to_vec(&root).map_err(|e|e.to_string())?;
        let record=QueryResultRecord{key:format!("{:x}:{:x}:{:x}",Sha256::digest(family),Sha256::digest(root.input),Sha256::digest(&payload)),payload,dependencies};
        roots.extend(QueryResults::new(store.clone(),ROOTS).map_err(|e|e.to_string())?.publish(&[record],None).map_err(|e|e.to_string())?);
    }
    let key=selector(family);let payload=serde_json::to_vec(&roots).map_err(|e|e.to_string())?;
    if payload.len()>32*1024{return Err("ordered block selector exceeds bound".into());}
    let edges=BTreeMap::from([(key.clone(),roots.iter().map(QueryResultDescriptor::locator).collect())]);
    match store.commit_with_dependencies(&[],&[Change::Put(key,payload)],&edges,None).map_err(|e|e.to_string())?{Commit::Applied=>Ok(roots),Commit::Conflict=>Err("ordered block selector publication conflict".into())}
}

/// Read only compact metadata first. Text payloads hydrate after current source,
/// macro and conditional licenses have accepted this candidate.
pub(super) fn read(store:&Store,family:[u8;32],project:&Path)->Result<Vec<ordered_blocks::BlockResult>,String>{
    let mut values=store.read_many_bounded(&[selector(family)],32*1024,32*1024,None).map_err(|e|e.to_string())?.values;
    let Some(bytes)=values.pop().flatten() else{return Ok(Vec::new());};
    let descriptors:Vec<QueryResultDescriptor>=serde_json::from_slice(&bytes).map_err(|e|e.to_string())?;
    if descriptors.len()>2{return Err("ordered selector variant bound".into());}
    read_descriptors(store,family,&descriptors,project,None)
}
pub(super) fn read_descriptors(store:&Store,family:[u8;32],descriptors:&[QueryResultDescriptor],project:&Path,parent_pin:Option<&dm_store::RootPin>)->Result<Vec<ordered_blocks::BlockResult>,String>{
    if descriptors.len()>2{return Err("ordered descriptor variant bound".into());}
    let pins=if let Some(pin)=parent_pin{vec![pin.clone();descriptors.len()]}else{
        let mut pins=Vec::with_capacity(descriptors.len());for descriptor in descriptors{let batch=store.read_many_bounded(&[descriptor.locator()],4096,4096,None).map_err(|e|e.to_string())?;let witness=batch.witnesses.first().ok_or("ordered root witness missing")?;pins.push(store.pin_named_root(witness,None).map_err(|e|e.to_string())?);}pins
    };
    let roots=QueryResults::new(store.clone(),ROOTS).map_err(|e|e.to_string())?.read_many(&descriptors,32*1024,64*1024,None).map_err(|e|e.to_string())?;
    let mut output=Vec::new();
    for ((descriptor,bytes),pin) in descriptors.iter().zip(roots).zip(pins){let bytes=bytes.ok_or("ordered root missing")?;let root:Root=serde_json::from_slice(&bytes).map_err(|e|e.to_string())?;
        if descriptor.key()!=format!("{:x}:{:x}:{:x}",Sha256::digest(family),Sha256::digest(root.input),Sha256::digest(&bytes)){return Err("ordered addressed root mismatch".into());}
        if root.version!=2||root.compiler!=cache_compiler_fingerprint()||root.family!=family||root.metadata_len>PUBLICATION_BYTES||root.metadata.len()!=root.metadata_len.div_ceil(PAGE)||root.license_len>PUBLICATION_BYTES||root.license.len()!=root.license_len.div_ceil(PAGE){return Err("ordered root identity or shape mismatch".into());}
        if root.metadata.iter().enumerate().any(|(ordinal,descriptor)|descriptor.key()!=format!("{}:{ordinal}",root.metadata_sha.iter().map(|byte|format!("{byte:02x}")).collect::<String>())){return Err("ordered metadata address mismatch".into());}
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
        output.push(ordered_blocks::BlockResult{effect:block.effect,receipt,pin:Some(pin),layouts:block.layouts,pieces:Vec::new(),project:project.to_path_buf(),deferred_bytes:block.text_bytes,backing:block.pieces,owner:block.owner,conditionals:block.conditionals.iter().map(|c|Conditional{parent_active:c[0]!=0,branch_taken:c[1]!=0,active:c[2]!=0,else_seen:c[3]!=0}).collect(),source_lines:block.source_lines,physical_start:block.physical_start,line_sensitive:block.line_sensitive,charge:0});
    }
    Ok(output)
}
pub(super) fn hydrate(store:&Store,result:&ordered_blocks::BlockResult)->Result<Vec<Arc<str>>,String>{
    let parts=QueryResults::new(store.clone(),PIECES).map_err(|e|e.to_string())?.read_many(&result.backing,PAGE,PAYLOAD,None).map_err(|e|e.to_string())?;
    let mut output=Vec::new();let mut writer=ExpansionWriter::default();
    for (descriptor,part) in result.backing.iter().zip(parts){let bytes=part.ok_or("ordered text piece missing")?;if descriptor.key()!=format!("{:x}",Sha256::digest(&bytes)){return Err("ordered text address mismatch".into());}let text=String::from_utf8(bytes).map_err(|e|e.to_string())?;let text:Arc<str>=Arc::from(text);writer.push_shared(Arc::clone(&text));output.push(text);}
    if writer.len()!=result.deferred_bytes{return Err("ordered payload extent mismatch".into());}
    for((unit,digest),valid)in result.receipt.units.iter().zip(&result.receipt.unit_digests).zip(&result.receipt.unit_flat_validity){if !valid{continue;}if unit.output_span.start>unit.output_span.end||unit.output_span.end>writer.len()||writer.digest(unit.output_span.start,unit.output_span.end)?!=*digest{return Err("ordered child text receipt mismatch".into());}}
    Ok(output)
}
