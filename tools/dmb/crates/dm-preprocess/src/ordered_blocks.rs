//! Source-ordered expansion results. Candidate payloads carry no validity bit:
//! the shared tracked include readset query licenses each replay against the
//! current source leaves and exact entry macro/directive state.
use super::*;
const LIMIT: usize = 64 * 1024 * 1024;
pub(super) const LINES: usize = 16;

#[derive(Clone, Copy)]
pub(super) struct Checkpoint {
    pub bytes: usize, pub line: usize, pub reads: usize, pub origins: usize,
    pub units: usize, pub diagnostics: usize, pub macros: usize,
    pub directories: usize, pub maps: usize, pub skins: usize, pub manifests: usize,
}
impl Checkpoint {
    pub fn capture<P: SourceProvider>(context: &Context<'_, P>) -> Self {
        Self { bytes:context.expanded.len(),line:context.output_line,reads:context.reads.len(),
            origins:context.origin_count(),units:context.output.units.len(),
            diagnostics:context.output.diagnostics.len(),macros:context.macro_changes.len(),
            directories:context.file_dir_changes.len(),maps:context.output.map_includes.len(),
            skins:context.output.skin_includes.len(),manifests:context.manifest_lines.len() }
    }
}
#[derive(Clone)]
pub(super) struct BlockResult {
    // Fixed admission includes the optional publication receipt before it is minted.
    pub metadata:Arc<std::sync::Mutex<Option<Arc<ordered_blocks_disk::MetadataReceipt>>>>,
    pub segments:Vec<dm_syntax::SourceSegment>,
    pub receipt: CachedUnit,
    pub pin:Option<dm_store::RootPin>,
    pub layouts:Vec<output_segments::PieceLayout>,
    pub effect:Option<[u8;32]>,
    pub pieces: Vec<Arc<str>>,
    pub conditionals: Vec<Conditional>,
    pub source_lines: usize,
    pub physical_start:usize,
    pub line_sensitive:bool,
    pub deferred_bytes:usize,
    pub backing:Vec<dm_store::QueryResultDescriptor>,
    pub owner:PathBuf,
    pub project:PathBuf,
    pub(super) charge: usize,
}
#[derive(Default)]
pub(super) struct OrderedBlocks {
    entries: BTreeMap<[u8;32], Vec<Arc<BlockResult>>>, bytes:usize,
    dirty:BTreeSet<[u8;32]>,
    attempted:BTreeSet<[u8;32]>,
    completed:Option<Arc<BlockResult>>,
    pub hits:usize,pub misses:usize,pub selective_hits:usize,pub full_hits:usize,
}
impl OrderedBlocks {
    pub(super) fn refresh_literals(&mut self,produced:&literal_receipts::Produced){
        for (key,rows) in &mut self.entries {for row in rows {let Some(receipt)=row.receipt.with_literal_receipts(produced)else{continue;};
            let charge=row.charge.saturating_sub(row.receipt.resident_bytes()).saturating_add(receipt.resident_bytes());
            if charge>8*1024*1024||self.bytes.saturating_sub(row.charge).saturating_add(charge)>LIMIT{continue;}
            let mut value=(**row).clone();value.receipt=receipt;value.metadata=Default::default();value.charge=charge;self.bytes=self.bytes.saturating_sub(row.charge).saturating_add(charge);*row=Arc::new(value);self.dirty.insert(*key);
        }}
    }
    pub fn bytes(&self)->usize {self.bytes+(self.dirty.len()+self.attempted.len())*96}
    pub fn clear(&mut self){self.entries.clear();self.dirty.clear();self.attempted.clear();self.bytes=0;self.completed=None;}
    pub fn start(&mut self){self.attempted.clear();}
    pub fn pending(&self)->bool{!self.dirty.is_empty()}
    pub fn publish_pending(&mut self,store:&dm_store::Store)->Result<(),String>{
        let mut pending=Vec::new();let mut keys=Vec::new();let mut bytes=0usize;
        for key in self.dirty.iter().copied().collect::<Vec<_>>(){
            if let Some(rows)=self.entries.get(&key){
                let row=ordered_blocks_disk::prepare(store,key,rows)?;
                let charge=row.retained_bytes();
                if !pending.is_empty()&&(pending.len()==32||bytes.saturating_add(charge)>8*1024*1024){
                    ordered_blocks_disk::finish_many(store,std::mem::take(&mut pending))?;
                    for key in keys.drain(..){self.dirty.remove(&key);}bytes=0;
                }
                bytes=bytes.saturating_add(charge);pending.push(row);keys.push(key);
            }else{self.dirty.remove(&key);}
        }
        if !pending.is_empty(){ordered_blocks_disk::finish_many(store,pending)?;for key in keys{self.dirty.remove(&key);}}
        Ok(())
    }
    pub fn reset_completed(&mut self){self.completed=None;}
    pub fn take_completed(&mut self)->Option<Arc<BlockResult>>{self.completed.take()}
    pub fn candidates(&self,key:&[u8;32])->Vec<Arc<BlockResult>>{self.entries.get(key).cloned().unwrap_or_default()}
    pub fn insert(&mut self,key:[u8;32],mut result:BlockResult){
        // Charge entire shared backing allocations, never just logical slices.
        result.charge=ordered_blocks_disk::METADATA_RECEIPT_BYTES+result.segments.capacity()*std::mem::size_of::<dm_syntax::SourceSegment>()+result.segments.iter().map(|segment|segment.text.len()+output_segments::layout(segment).bytes()+segment.backing.as_ref().map_or(0,|backing|backing.resident_bytes())).sum::<usize>()+result.receipt.resident_bytes()+result.pieces.iter().map(|piece|piece.len()+64).sum::<usize>()
            +result.pieces.capacity()*std::mem::size_of::<Arc<str>>()
            +result.conditionals.capacity()*std::mem::size_of::<Conditional>()+(result.owner.as_os_str().len()+result.project.as_os_str().len())*2
            +result.layouts.iter().map(output_segments::PieceLayout::bytes).sum::<usize>()+result.layouts.capacity()*std::mem::size_of::<output_segments::PieceLayout>()
            +result.pin.as_ref().map_or(0,dm_store::RootPin::retained_bytes)
            +result.backing.iter().map(|descriptor|descriptor.key().len()+descriptor.locator().name.len()+512).sum::<usize>()+512;
        if result.charge>8*1024*1024{return;}
        if let Some(existing)=self.entries.get_mut(&key){
            if let Some(index)=existing.iter().position(|old|old.receipt.input_digest==result.receipt.input_digest){self.bytes-=existing.remove(index).charge;}
        }
        while self.bytes.saturating_add(result.charge)>LIMIT || self.entries.len()>=1024 {
            let Some((removed,old))=self.entries.pop_first() else {break;};self.dirty.remove(&removed);self.bytes-=old.iter().map(|entry|entry.charge).sum::<usize>();
        }
        self.bytes+=result.charge;let entries=self.entries.entry(key).or_default();let result=Arc::new(result);self.completed=Some(Arc::clone(&result));entries.push(result);
        if entries.len()>2{self.bytes-=entries.remove(0).charge;}
        self.dirty.insert(key);
    }
}
pub(super) fn fragment(lines:&[LogicalLine])->[u8;32]{let mut hash=Sha256::new();hash.update(b"ordered-program-fragment-v1");for line in lines{hash.update(line.identity);}hash.finalize().into()}
fn scoped_path(hash:&mut Sha256,path:&Path,project:&Path){
    let(relative,name)=match path.strip_prefix(project){Ok(name)=>(true,name),Err(_)=>(false,path)};
    let name=name.to_string_lossy().replace('\\',"/");hash.update([relative as u8]);hash.update((name.len()as u64).to_le_bytes());hash.update(name.as_bytes());
}
pub(super) fn key<P:SourceProvider>(context:&Context<'_,P>,path:&Path,source:[u8;32],_ordinal:usize,_line:usize,conditionals:&[Conditional])->[u8;32]{
    let mut hash=Sha256::new();hash.update(b"ordered-expansion-block-v4-stable-relative");
    scoped_path(&mut hash,path,&context.project_dir);
    hash.update(source);
    hash.update((conditionals.len()as u64).to_le_bytes());
    for entry in conditionals{hash.update([entry.parent_active as u8,entry.branch_taken as u8,entry.active as u8,entry.else_seen as u8]);}
    for(path,definition)in context.output.file_dirs.iter().zip(&context.file_dir_definitions){
        scoped_path(&mut hash,path,&context.project_dir);hash.update(macro_hash("FILE_DIR",definition));
    }
    hash.finalize().into()
}

pub(super) fn valid_shift(entry:&CachedUnit,path:&Path,project:&Path,shift:isize)->bool{
 !entry.origins.runs.iter().any(|run|run.path.is_none()&&(run.source.checked_add_signed(shift).is_none_or(|line|line==0)||run.source.checked_add(run.stride.saturating_mul(run.count.saturating_sub(1))).and_then(|last|last.checked_add_signed(shift)).is_none_or(|line|line==0)))&&!entry.manifest_lines.iter().any(|(_,relative,line)|project.join(relative)==path&&line.checked_add_signed(shift).is_none_or(|line|line==0))
}
impl<P:SourceProvider> Context<'_,P>{
    pub(super) fn replay_block(&mut self,key:[u8;32],path:&Path,conditionals:&mut Vec<Conditional>,line:&mut usize)->bool{
        if let Some(cache)=self.cache.as_deref_mut(){
            if cache.ordered_blocks.candidates(&key).is_empty() && cache.ordered_blocks.attempted.len()<1024 && cache.ordered_blocks.attempted.insert(key){
                if cache.disk_store.is_none(){if let Some((database,_))=&cache.disk{if let Ok(store)=cache.cache_factory.open(database){cache.disk_store=Some((database.clone(),store));}}}
                if let Some((_,store))=&cache.disk_store{
                    match ordered_blocks_disk::read(store,key,&self.project_dir){Ok(rows)=>{for row in rows{
                        if row.owner!=path.strip_prefix(&self.project_dir).unwrap_or(path){continue;}
                        // Metadata is bounded independently; deferred payloads are
                        // read only after their current semantic license succeeds.
                        cache.ordered_blocks.insert(key,row);cache.ordered_blocks.dirty.remove(&key);
                    }},Err(error)=>{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE ordered expansion result rejected: {error}");}}}
                }
            }
        }
        let candidate=self.cache.as_ref().and_then(|cache|{
            cache.ordered_blocks.candidates(&key).into_iter().find(|result|{
                let receipt=&result.receipt;
                (!result.line_sensitive||result.physical_start==*line)&&receipt.input_digest==dependency_digest(receipt.macro_dependencies.as_deref(),&self.macros,self.macros.digest(),key)
            })
        });
        let prior_rebindings=self.cache.as_ref().map_or(0,|cache|cache.child_rebindings);
        let candidate=candidate.filter(|result|self.demand_children(&result.receipt.child_recipes));
        let candidate=candidate.map(|result|{
            if self.cache.as_ref().is_some_and(|cache|cache.child_rebindings!=prior_rebindings){let mut renewed=(*result).clone();let names=child_results::renewed_names(&renewed.receipt);renewed.receipt.input_digest=dependency_digest(names.as_deref(),&self.macros,self.macros.digest(),key);renewed.receipt.macro_dependencies=names.map(Arc::from);if let Some(cache)=self.cache.as_deref_mut(){cache.ordered_blocks.insert(key,renewed.clone());}Arc::new(renewed)}else{result}
        });
        let candidate=candidate.and_then(|result|self.cache.as_deref_mut().and_then(|cache|{
            let receipt=&result.receipt;
            let query_key=include_queries::node_key(path,receipt.source_digest,receipt.input_digest,*receipt.query_readset.get_or_init(||include_queries::dependency_identity(&receipt.dependencies)));
            let valid=cache.include_queries.current_receipt(query_key,&receipt.dependencies,&self.project_dir,&self.stack,receipt.dependency_node.as_ref())
                .unwrap_or_else(||receipt.dependencies.iter().all(|(relative,expected)|{
                    let path=normalize(self.project_dir.join(relative));!self.stack.contains(&path)&&self.provider.fingerprint(&path).is_ok_and(|digest|digest==*expected)
                }));
            if !valid{return None;}cache.ordered_blocks.hits+=1;
            if receipt.macro_dependencies.is_some(){cache.ordered_blocks.selective_hits+=1;}else{cache.ordered_blocks.full_hits+=1;}Some(result)
        }));
        let Some(result)=candidate else {if let Some(cache)=self.cache.as_deref_mut(){cache.ordered_blocks.misses+=1;}return false;};
        let deferred=result.pieces.is_empty()&&!result.backing.is_empty()&&result.layouts.len()==result.backing.len()&&result.pin.is_some();
        let result=if deferred||!result.pieces.is_empty()||result.backing.is_empty(){result}else{
            let Some(cache)=self.cache.as_deref_mut() else{return false;};
            let Some((_,store))=&cache.disk_store else{return false;};
            let pieces=match ordered_blocks_disk::hydrate(store,&result){Ok(pieces)=>pieces,Err(error)=>{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE ordered expansion payload rejected: {error}");}return false;}};
            let mut resident=(*result).clone();resident.pieces=pieces;resident.deferred_bytes=0;
            let was_dirty=cache.ordered_blocks.dirty.contains(&key);
            cache.ordered_blocks.insert(key,resident.clone());if !was_dirty{cache.ordered_blocks.dirty.remove(&key);}Arc::new(resident)
        };
        let Some(source_shift)=isize::try_from(*line).ok().and_then(|current|isize::try_from(result.physical_start).ok().and_then(|prior|current.checked_sub(prior)))else{return false;};
        if !valid_shift(&result.receipt,path,&self.project_dir,source_shift){return false;}
        self.expanded.commit();let piece_start=self.expanded.pieces.len();
        if !result.segments.is_empty(){
            self.replay_receipt_shifted(&result.receipt,path,Some(&[]),source_shift);
            for segment in &result.segments{self.expanded.push_segment(segment.clone());}
        }else if deferred{
            let Some((_,store))=self.cache.as_ref().and_then(|cache|cache.disk_store.as_ref())else{return false;};let Some(pin)=result.pin.as_ref()else{return false;};
            let segments=result.layouts.iter().zip(&result.backing).map(|(layout,descriptor)|output_segments::addressed(layout,Arc::from(""),descriptor,store,pin)).collect::<Vec<_>>();
            self.replay_receipt_shifted(&result.receipt,path,Some(&[]),source_shift);
            for segment in segments{self.expanded.push_segment(segment);}
        }else{
            self.replay_receipt_shifted(&result.receipt,path,Some(&result.pieces),source_shift);
            if result.layouts.len()==result.pieces.len(){for(index,(layout,piece))in result.layouts.iter().zip(&result.pieces).enumerate(){
                let segment=match (result.backing.get(index),result.pin.as_ref(),self.cache.as_ref().and_then(|cache|cache.disk_store.as_ref())){(Some(descriptor),Some(pin),Some((_,store)))=>output_segments::addressed(layout,Arc::clone(piece),descriptor,store,pin),_=>layout.segment(Arc::clone(piece),None)};
                self.expanded.producer.insert(piece_start+index,segment);
            }}
        }
        if let Some(cache)=self.cache.as_deref_mut(){cache.ordered_blocks.completed=Some(Arc::clone(&result));}
        *conditionals=result.conditionals.clone();*line+=result.source_lines;true
    }
    pub(super) fn publish_block(&mut self,key:[u8;32],path:&Path,source:[u8;32],source_len:usize,checkpoint:Checkpoint,conditionals:&[Conditional],source_lines:usize,incoming:&MacroEnvironment,names:Option<Vec<String>>,direct:Option<Vec<String>>,physical_start:usize,line_sensitive:bool){
        if self.output.diagnostics.len()!=checkpoint.diagnostics || self.output.units.len()-checkpoint.units>MAX_CACHED_ORIGINS{return;}
        let Some(receipt)=self.capture_receipt(path,source,source_len,dependency_digest(names.as_deref(),incoming,incoming.digest(),key),names,direct,checkpoint) else{return;};
        if let Some(node)=&receipt.dependency_node{self.reads.collapse_since(checkpoint.reads,Arc::clone(node));}
        let Ok(segments)=self.expanded.producer_range(checkpoint.bytes,self.expanded.len())else{return;};
        let pieces=Vec::new();
        let result=BlockResult{metadata:Default::default(),segments,effect:receipt.effect_identity(Some(&pieces)),receipt,pin:None,layouts:Vec::new(),pieces,project:self.project_dir.clone(),deferred_bytes:0,backing:Vec::new(),owner:path.strip_prefix(&self.project_dir).unwrap_or(path).to_path_buf(),conditionals:conditionals.to_vec(),source_lines,physical_start,line_sensitive,charge:0};
        if let Some(cache)=self.cache.as_deref_mut(){cache.ordered_blocks.insert(key,result);}
    }
}
