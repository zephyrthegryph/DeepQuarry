//! Common addressed query-result transport for ordered expansion blocks.
//! The selector owns a compact root; that root owns metadata pages, recorded
//! input roots and immutable text pages in the same transactional Store.
use super::*;
use dm_store::{Change, Commit, Key, QueryResultDescriptor, QueryResultRecord, QueryResults, Store};
const SELECTORS:&str="preprocess-ordered-selectors-v1";
const ROOTS:&str="preprocess-ordered-roots-v1";
const METADATA:&str="preprocess-ordered-metadata-v1";
const PIECES:&str="preprocess-ordered-pieces-v1";
const PAGE:usize=512*1024;
const PAYLOAD:usize=8*1024*1024;

#[derive(Serialize,Deserialize)]
struct StoredBlock { entry:DiskEntry, pieces:Vec<QueryResultDescriptor>, conditionals:Vec<[u8;4]>, source_lines:usize, owner:PathBuf,text_bytes:usize }
#[derive(Serialize,Deserialize)]
struct Root {version:u8,compiler:String,family:[u8;32],input:[u8;32],metadata_sha:[u8;32],metadata_len:usize,metadata:Vec<QueryResultDescriptor>}
fn selector(family:[u8;32])->Key{
    let mut hash=Sha256::new();hash.update(cache_compiler_fingerprint());hash.update(family);
    Key::new(SELECTORS,format!("{:x}",hash.finalize()))
}
pub(super) fn publish(store:&Store,family:[u8;32],results:&[Arc<ordered_blocks::BlockResult>])->Result<(),String>{
    let mut roots=Vec::new();
    for result in results{
        let hydrated;
        let result=if result.backing.is_empty(){result.as_ref()}else{
            let mut value=(**result).clone();value.pieces=hydrate(store,result)?;value.backing.clear();value.deferred_bytes=0;hydrated=value;&hydrated
        };
        let pieces=QueryResults::new(store.clone(),PIECES).map_err(|e|e.to_string())?;
        let mut descriptors=BTreeMap::new();let mut ordered=Vec::new();
        let mut pending=BTreeMap::<String,Vec<u8>>::new();let mut bytes=0usize;
        let flush=|pending:&mut BTreeMap<String,Vec<u8>>,descriptors:&mut BTreeMap<String,QueryResultDescriptor>|->Result<(),String>{
            let rows=pending.iter().map(|(key,payload)|QueryResultRecord{key:key.clone(),payload:payload.clone(),dependencies:Vec::new()}).collect::<Vec<_>>();
            for descriptor in pieces.publish(&rows,None).map_err(|e|e.to_string())?{descriptors.insert(descriptor.key().to_owned(),descriptor);}
            pending.clear();Ok(())
        };
        for piece in &result.pieces{for part in piece.as_bytes().chunks(PAGE){
            let key=format!("{:x}",Sha256::digest(part));ordered.push(key.clone());
            if descriptors.contains_key(&key)||pending.contains_key(&key){continue;}
            if bytes.saturating_add(part.len())>2*1024*1024{flush(&mut pending,&mut descriptors)?;bytes=0;}
            bytes+=part.len();pending.insert(key,part.to_vec());
        }}
        if !pending.is_empty(){flush(&mut pending,&mut descriptors)?;}
        if ordered.len()>1022{return Err("ordered block piece fanout exceeds bound".into());}
        let piece_descriptors=ordered.iter().map(|key|descriptors[key].clone()).collect::<Vec<_>>();
        let entry=DiskEntry::from(&result.receipt);
        let input=query_results::input_root(store,&result.owner,&entry)?;
        let block=StoredBlock{entry,pieces:piece_descriptors.clone(),conditionals:result.conditionals.iter().map(|c|[c.parent_active as u8,c.branch_taken as u8,c.active as u8,c.else_seen as u8]).collect(),source_lines:result.source_lines,owner:result.owner.clone(),text_bytes:result.pieces.iter().map(|piece|piece.len()).sum()};
        let metadata=serde_json::to_vec(&block).map_err(|e|e.to_string())?;
        if metadata.len()>PUBLICATION_BYTES{return Err("ordered block metadata exceeds2MiB".into());}
        let digest:[u8;32]=Sha256::digest(&metadata).into();
        let mut children=piece_descriptors.iter().map(QueryResultDescriptor::locator).collect::<Vec<_>>();children.push(input);
        // Chunk metadata too; no whole-project expansion is serialized here.
        let metadata_rows=metadata.chunks(PAGE).enumerate().map(|(ordinal,payload)|QueryResultRecord{key:format!("{:x}:{ordinal}",Sha256::digest(&metadata)),payload:payload.to_vec(),dependencies:children.clone()}).collect::<Vec<_>>();
        let addressed=QueryResults::new(store.clone(),METADATA).map_err(|e|e.to_string())?.publish(&metadata_rows,None).map_err(|e|e.to_string())?;
        let root=Root{version:1,compiler:cache_compiler_fingerprint(),family,input:result.receipt.input_digest,metadata_sha:digest,metadata_len:metadata.len(),metadata:addressed};
        let dependencies=root.metadata.iter().map(QueryResultDescriptor::locator).collect();
        let payload=serde_json::to_vec(&root).map_err(|e|e.to_string())?;
        let record=QueryResultRecord{key:format!("{:x}:{:x}:{:x}",Sha256::digest(family),Sha256::digest(root.input),Sha256::digest(&payload)),payload,dependencies};
        roots.extend(QueryResults::new(store.clone(),ROOTS).map_err(|e|e.to_string())?.publish(&[record],None).map_err(|e|e.to_string())?);
    }
    let key=selector(family);let payload=serde_json::to_vec(&roots).map_err(|e|e.to_string())?;
    if payload.len()>32*1024{return Err("ordered block selector exceeds bound".into());}
    let edges=BTreeMap::from([(key.clone(),roots.iter().map(QueryResultDescriptor::locator).collect())]);
    match store.commit_with_dependencies(&[],&[Change::Put(key,payload)],&edges,None).map_err(|e|e.to_string())?{Commit::Applied=>Ok(()),Commit::Conflict=>Err("ordered block selector publication conflict".into())}
}

/// Read only compact metadata first. Text payloads hydrate after current source,
/// macro and conditional licenses have accepted this candidate.
pub(super) fn read(store:&Store,family:[u8;32])->Result<Vec<ordered_blocks::BlockResult>,String>{
    let mut values=store.read_many_bounded(&[selector(family)],32*1024,32*1024,None).map_err(|e|e.to_string())?.values;
    let Some(bytes)=values.pop().flatten() else{return Ok(Vec::new());};
    let descriptors:Vec<QueryResultDescriptor>=serde_json::from_slice(&bytes).map_err(|e|e.to_string())?;
    if descriptors.len()>2{return Err("ordered selector variant bound".into());}
    let roots=QueryResults::new(store.clone(),ROOTS).map_err(|e|e.to_string())?.read_many(&descriptors,32*1024,64*1024,None).map_err(|e|e.to_string())?;
    let mut output=Vec::new();
    for (descriptor,bytes) in descriptors.iter().zip(roots){let bytes=bytes.ok_or("ordered root missing")?;let root:Root=serde_json::from_slice(&bytes).map_err(|e|e.to_string())?;
        if descriptor.key()!=format!("{:x}:{:x}:{:x}",Sha256::digest(family),Sha256::digest(root.input),Sha256::digest(&bytes)){return Err("ordered addressed root mismatch".into());}
        if root.version!=1||root.compiler!=cache_compiler_fingerprint()||root.family!=family||root.metadata_len>PUBLICATION_BYTES||root.metadata.len()!=root.metadata_len.div_ceil(PAGE){return Err("ordered root identity or shape mismatch".into());}
        if root.metadata.iter().enumerate().any(|(ordinal,descriptor)|descriptor.key()!=format!("{}:{ordinal}",root.metadata_sha.iter().map(|byte|format!("{byte:02x}")).collect::<String>())){return Err("ordered metadata address mismatch".into());}
        let parts=QueryResults::new(store.clone(),METADATA).map_err(|e|e.to_string())?.read_many(&root.metadata,PAGE,PUBLICATION_BYTES,None).map_err(|e|e.to_string())?;
        let mut metadata=Vec::with_capacity(root.metadata_len);
        for(ordinal,part)in parts.into_iter().enumerate(){let part=part.ok_or("ordered metadata missing")?;if part.len()!=(root.metadata_len-ordinal*PAGE).min(PAGE){return Err("ordered metadata extent mismatch".into());}metadata.extend(part);}
        if Sha256::digest(&metadata).as_slice()!=root.metadata_sha{return Err("ordered metadata digest mismatch".into());}
        let block:StoredBlock=serde_json::from_slice(&metadata).map_err(|e|e.to_string())?;
        if block.text_bytes>PAYLOAD||block.source_lines>64*1024||block.pieces.len()>block.text_bytes{return Err("ordered payload extent bound".into());}
        if block.entry.input_digest!=root.input||!block.entry.output_text.is_empty()||!block.entry.origins.valid()||block.entry.dependencies.len()>MAX_CACHED_PATHS||block.entry.units.len()>MAX_CACHED_ORIGINS||block.pieces.len()>1022||block.conditionals.len()>1024||block.conditionals.iter().flatten().any(|flag|*flag>1){return Err("ordered block shape mismatch".into());}
        let receipt=CachedUnit::from(block.entry);
        if receipt.units.len()!=receipt.unit_digests.len()||receipt.units.len()!=receipt.unit_parents.len()||!receipt.unit_parents.iter().enumerate().all(|(index,parent)|parent.is_none_or(|parent|parent>index&&parent<receipt.units.len())){return Err("ordered child inventory mismatch".into());}
        output.push(ordered_blocks::BlockResult{receipt,pieces:Vec::new(),deferred_bytes:block.text_bytes,backing:block.pieces,owner:block.owner,conditionals:block.conditionals.iter().map(|c|Conditional{parent_active:c[0]!=0,branch_taken:c[1]!=0,active:c[2]!=0,else_seen:c[3]!=0}).collect(),source_lines:block.source_lines,charge:0});
    }
    Ok(output)
}
pub(super) fn hydrate(store:&Store,result:&ordered_blocks::BlockResult)->Result<Vec<Arc<str>>,String>{
    let parts=QueryResults::new(store.clone(),PIECES).map_err(|e|e.to_string())?.read_many(&result.backing,PAGE,PAYLOAD,None).map_err(|e|e.to_string())?;
    let mut output=Vec::new();let mut writer=ExpansionWriter::default();
    for (descriptor,part) in result.backing.iter().zip(parts){let bytes=part.ok_or("ordered text piece missing")?;if descriptor.key()!=format!("{:x}",Sha256::digest(&bytes)){return Err("ordered text address mismatch".into());}let text=String::from_utf8(bytes).map_err(|e|e.to_string())?;let text:Arc<str>=Arc::from(text);writer.push_shared(Arc::clone(&text));output.push(text);}
    if writer.len()!=result.deferred_bytes{return Err("ordered payload extent mismatch".into());}
    for(unit,digest)in result.receipt.units.iter().zip(&result.receipt.unit_digests){if unit.output_span.start>unit.output_span.end||unit.output_span.end>writer.len()||writer.digest(unit.output_span.start,unit.output_span.end)!=*digest{return Err("ordered child text receipt mismatch".into());}}
    Ok(output)
}
