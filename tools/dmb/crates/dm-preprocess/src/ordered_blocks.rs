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
pub(super) struct BlockResult {
    pub receipt: CachedUnit,
    pub pieces: Vec<Arc<str>>,
    pub conditionals: Vec<Conditional>,
    pub source_lines: usize,
    charge: usize,
}
#[derive(Default)]
pub(super) struct OrderedBlocks {
    entries: BTreeMap<[u8;32], Vec<Arc<BlockResult>>>, bytes:usize,
    pub hits:usize,pub misses:usize,pub selective_hits:usize,pub full_hits:usize,
}
impl OrderedBlocks {
    pub fn bytes(&self)->usize {self.bytes}
    pub fn clear(&mut self){self.entries.clear();self.bytes=0;}
    pub fn candidates(&self,key:&[u8;32])->Vec<Arc<BlockResult>>{self.entries.get(key).cloned().unwrap_or_default()}
    pub fn insert(&mut self,key:[u8;32],mut result:BlockResult){
        // Charge entire shared backing allocations, never just logical slices.
        result.charge=result.receipt.resident_bytes()+result.pieces.iter().map(|piece|piece.len()+64).sum::<usize>()
            +result.pieces.capacity()*std::mem::size_of::<Arc<str>>()
            +result.conditionals.capacity()*std::mem::size_of::<Conditional>()+512;
        if result.charge>8*1024*1024{return;}
        if let Some(existing)=self.entries.get_mut(&key){
            if let Some(index)=existing.iter().position(|old|old.receipt.input_digest==result.receipt.input_digest){self.bytes-=existing.remove(index).charge;}
        }
        while self.bytes.saturating_add(result.charge)>LIMIT || self.entries.len()>=1024 {
            let Some((_,old))=self.entries.pop_first() else {break;};self.bytes-=old.iter().map(|entry|entry.charge).sum::<usize>();
        }
        self.bytes+=result.charge;let entries=self.entries.entry(key).or_default();entries.push(Arc::new(result));
        if entries.len()>2{self.bytes-=entries.remove(0).charge;}
    }
}
pub(super) fn fragment(lines:&[LogicalLine])->[u8;32]{let mut hash=Sha256::new();hash.update(b"ordered-program-fragment-v1");for line in lines{hash.update(line.identity);}hash.finalize().into()}
pub(super) fn key<P:SourceProvider>(context:&Context<'_,P>,path:&Path,source:[u8;32],ordinal:usize,line:usize,conditionals:&[Conditional])->[u8;32]{
    let mut hash=Sha256::new();hash.update(b"ordered-expansion-block-v2");
    let name=path.to_string_lossy();hash.update((name.len()as u64).to_le_bytes());hash.update(name.as_bytes());
    hash.update(source);hash.update((ordinal as u64).to_le_bytes());hash.update((line as u64).to_le_bytes());
    hash.update((conditionals.len()as u64).to_le_bytes());
    for entry in conditionals{hash.update([entry.parent_active as u8,entry.branch_taken as u8,entry.active as u8,entry.else_seen as u8]);}
    for(path,definition)in context.output.file_dirs.iter().zip(&context.file_dir_definitions){
        let name=path.to_string_lossy();hash.update((name.len()as u64).to_le_bytes());hash.update(name.as_bytes());hash.update(macro_hash("FILE_DIR",definition));
    }
    hash.finalize().into()
}

impl<P:SourceProvider> Context<'_,P>{
    pub(super) fn replay_block(&mut self,key:[u8;32],path:&Path,conditionals:&mut Vec<Conditional>,line:&mut usize)->bool{
        let candidate=self.cache.as_deref_mut().and_then(|cache|{
            let result=cache.ordered_blocks.candidates(&key).into_iter().find(|result|{
                let receipt=&result.receipt;
                receipt.input_digest==dependency_digest(receipt.macro_dependencies.as_deref(),&self.macros,self.macros.digest(),key)
            })?;
            let receipt=&result.receipt;
            let query_key=include_queries::node_key(path,receipt.source_digest,receipt.input_digest,*receipt.query_readset.get_or_init(||include_queries::dependency_identity(&receipt.dependencies)));
            let valid=cache.include_queries.current(query_key,&receipt.dependencies,&self.project_dir,&self.stack)
                .unwrap_or_else(||receipt.dependencies.iter().all(|(relative,expected)|{
                    let path=normalize(self.project_dir.join(relative));!self.stack.contains(&path)&&self.provider.fingerprint(&path).is_ok_and(|digest|digest==*expected)
                }));
            if !valid{return None;}cache.ordered_blocks.hits+=1;
            if receipt.macro_dependencies.is_some(){cache.ordered_blocks.selective_hits+=1;}else{cache.ordered_blocks.full_hits+=1;}Some(result)
        });
        let Some(result)=candidate else {if let Some(cache)=self.cache.as_deref_mut(){cache.ordered_blocks.misses+=1;}return false;};
        self.replay_receipt(&result.receipt,path,Some(&result.pieces));
        *conditionals=result.conditionals.clone();*line+=result.source_lines;true
    }
    pub(super) fn publish_block(&mut self,key:[u8;32],path:&Path,source:[u8;32],source_len:usize,checkpoint:Checkpoint,conditionals:&[Conditional],source_lines:usize,incoming:&MacroEnvironment,names:Option<Vec<String>>){
        if self.output.diagnostics.len()!=checkpoint.diagnostics || self.output.units.len()-checkpoint.units>MAX_CACHED_ORIGINS{return;}
        let Some(receipt)=self.capture_receipt(path,source,source_len,dependency_digest(names.as_deref(),incoming,incoming.digest(),key),names,checkpoint,false) else{return;};
        let pieces=self.expanded.shared_range(checkpoint.bytes,self.expanded.len());
        let result=BlockResult{receipt,pieces,conditionals:conditionals.to_vec(),source_lines,charge:0};
        if let Some(cache)=self.cache.as_deref_mut(){cache.ordered_blocks.insert(key,result);}
    }
}
