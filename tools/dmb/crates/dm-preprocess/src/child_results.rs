//! Ordered child-result demand uses the ordinary directive executor. A result
//! slot owns its current source receipt; unchanged effects can therefore retain
//! parent payloads without retaining an obsolete terminal source proof.
use super::*;
use std::sync::RwLock;
static RESULT_SLOTS:AtomicU64=AtomicU64::new(1);
pub(super) struct ChildResult {pub key:[u8;32],pub effect:[u8;32],current:RwLock<Arc<dependency_reads::ReadNode>>}
impl ChildResult {
    pub fn restore(effect:[u8;32],reads:Arc<dependency_reads::ReadNode>)->Option<Arc<Self>>{
        let serial=RESULT_SLOTS.fetch_update(Ordering::Relaxed,Ordering::Relaxed,|id|id.checked_add(1)).ok()?;
        let mut hash=Sha256::new();hash.update(b"ordered-child-runtime-result-slot-v1");hash.update(serial.to_le_bytes());
        Some(Arc::new(Self{key:hash.finalize().into(),effect,current:RwLock::new(reads)}))
    }
    pub fn current(&self)->Arc<dependency_reads::ReadNode>{Arc::clone(&self.current.read().unwrap())}
    fn rebind(&self,node:Arc<dependency_reads::ReadNode>)->bool{
        let mut current=self.current.write().unwrap();
        // Existing parent residency was charged for this retained closure. A
        // larger replacement must take ordinary derivation/admission instead.
        if node.charge>current.charge{return false;}*current=node;true
    }
}
#[derive(Clone)]
pub(super) struct Recipe {pub path:PathBuf,pub writes:Vec<(String,Option<Macro>)>,pub directories:Vec<FileDirChange>,pub result:Arc<ChildResult>,pub charge:usize}
pub(super) struct Frame {pub macros:usize,pub directories:usize,pub recipes:Vec<Recipe>,pub charge:usize,pub supported:bool}
impl Frame {pub fn new(macros:usize,directories:usize)->Self{Self{macros,directories,recipes:Vec::new(),charge:0,supported:true}}}
pub(super) struct Outcome {pub effect:[u8;32],pub reads:Arc<dependency_reads::ReadNode>}
impl<P:SourceProvider> Context<'_,P>{
    pub(super) fn visit(&mut self,path:PathBuf){
        let path=normalize(path);let start=self.reads.len();let entry_scope=self.macros.digest();
        let transition=self.recipe_frames.last().filter(|frame|frame.supported).and_then(|frame|{
            let writes=&self.macro_changes[frame.macros..];let directories=&self.file_dir_changes[frame.directories..];
            let charge=256+path.as_os_str().len()*2+writes.iter().map(|(name,value)|name.len()+96+value.as_ref().map_or(0,|value|value.replacement.len()+value.parameters.as_ref().map_or(0,|names|names.iter().map(|name|name.len()+32).sum()))).sum::<usize>()
                +directories.iter().map(|dir|match dir{FileDirChange::Push(path,value)=>128+path.as_os_str().len()*2+value.replacement.len(),FileDirChange::Pop=>32}).sum::<usize>();
            let live=self.recipe_frames.iter().fold(0usize,|bytes,frame|bytes.saturating_add(frame.charge));
            (self.recipe_frames.len()<=64&&live.saturating_add(charge)<=8*1024*1024&&frame.charge.saturating_add(charge)<=2*1024*1024&&frame.recipes.len()<1024).then(||(writes.to_vec(),directories.to_vec(),charge))
        });
        self.recipe_frames.push(Frame::new(self.macro_changes.len(),self.file_dir_changes.len()));
        self.last_unit_outcome=None;self.visit_inner(path.clone());
        self.recipe_frames.pop();
        let outcome=self.last_unit_outcome.take();
        if let Some(frame)=self.recipe_frames.last_mut(){
            if let (Some((writes,directories,charge)),Some(outcome))=(transition,outcome){
                // Slot ownership is occurrence-local. Equal effects/scopes must
                // not alias mutable source licenses belonging to two producers.
                // This runtime identity never enters semantic output identity.
                let Some(serial)=RESULT_SLOTS.fetch_update(Ordering::Relaxed,Ordering::Relaxed,|id|id.checked_add(1)).ok() else{frame.supported=false;return;};
                let mut hash=Sha256::new();hash.update(b"ordered-child-runtime-result-slot-v1");hash.update(serial.to_le_bytes());
                let name=path.strip_prefix(&self.project_dir).unwrap_or(&path).to_string_lossy();hash.update((name.len()as u64).to_le_bytes());hash.update(name.as_bytes());
                hash.update((frame.recipes.len()as u64).to_le_bytes());hash.update(outcome.effect);
                hash.update(entry_scope);
                for(path,value)in self.output.file_dirs.iter().zip(&self.file_dir_definitions){let name=path.strip_prefix(&self.project_dir).unwrap_or(path).to_string_lossy();hash.update((name.len()as u64).to_le_bytes());hash.update(name.as_bytes());hash.update(macro_hash("FILE_DIR",value));}
                for ancestor in &self.stack{let name=ancestor.strip_prefix(&self.project_dir).unwrap_or(ancestor).to_string_lossy();hash.update((name.len()as u64).to_le_bytes());hash.update(name.as_bytes());}
                let result=Arc::new(ChildResult{key:hash.finalize().into(),effect:outcome.effect,current:RwLock::new(outcome.reads)});
                self.reads.collapse_since(start,dependency_reads::DependencyReads::compose(vec![dependency_reads::ReadRoot::Result(Arc::clone(&result))]));
                frame.charge+=charge;frame.recipes.push(Recipe{path,writes,directories,result,charge});
            }else{frame.supported=false;}
        }
    }
    /// Re-derive only dirty children under the parent's actual incoming scope
    /// plus the recorded preceding ordered effects. A changed child stops the
    /// probe before any subsequent child is interpreted under old transitions.
    pub(super) fn demand_children(&mut self,recipes:&[Recipe])->bool{
        for recipe in recipes{
            // Parents carrying recipes deliberately retain the complete entry
            // macro license. Prior child effects are unchanged in this authored
            // order, so a green current source result needs no scope rebuild.
            if self.cache.as_deref_mut().and_then(|cache|cache.include_queries.result_green(&recipe.result))==Some(true){continue;}
            let mut macros=self.macros.clone();for(name,value)in &recipe.writes{macros.set(name.clone(),value.clone());}
            let mut output=PreprocessedProject::default();output.file_dirs=self.output.file_dirs.clone();
            let mut definitions=self.file_dir_definitions.clone();
            for change in &recipe.directories{match change{FileDirChange::Push(path,value)=>{output.file_dirs.push(path.clone());definitions.push(value.clone());},FileDirChange::Pop=>{output.file_dirs.pop();definitions.pop();}}}
            let cache=self.cache.take();
            let mut fork=Context{provider:self.provider,cache,output,origin_builder:Some(SourceMapBuilder::default()),expanded:ExpansionWriter::default(),stack:self.stack.clone(),output_line:1,macros,macro_reads:MacroReads::default(),file_dir_changes:Vec::new(),file_dir_definitions:definitions,project_dir:self.project_dir.clone(),manifest_lines:Vec::new(),reads:Default::default(),macro_changes:Vec::new(),recipe_frames:Vec::new(),last_unit_outcome:None};
            // The wrapper deliberately has no parent frame: this demand cannot
            // mutate the caller's recipe inventory or emitted output.
            fork.recipe_frames.push(Frame::new(0,0));fork.visit_inner(recipe.path.clone());let outcome=fork.last_unit_outcome.take();self.cache=fork.cache.take();
            let Some(outcome)=outcome else{return false;};if outcome.effect!=recipe.result.effect{return false;}
            let changed=recipe.result.current().identity!=outcome.reads.identity;
            if !recipe.result.rebind(outcome.reads){return false;}
            if let Some(cache)=self.cache.as_deref_mut(){cache.include_queries.refresh_result(&recipe.result);if changed{cache.child_rebindings=cache.child_rebindings.saturating_add(1);}}
        }true
    }
}
