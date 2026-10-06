//! Ordered child-result demand uses the ordinary directive executor. A result
//! slot owns its current source receipt; unchanged effects can therefore retain
//! parent payloads without retaining an obsolete terminal source proof.
use super::*;
use std::sync::RwLock;
static RESULT_SLOTS:AtomicU64=AtomicU64::new(1);
#[derive(Clone,Default,Serialize,Deserialize)]
pub(super) struct MacroLicense{pub names:Option<Arc<[String]>>,pub expected:[u8;32]}
impl MacroLicense{fn bytes(&self)->usize{128+self.names.as_ref().map_or(0,|names|names.iter().map(|name|name.len()+std::mem::size_of::<String>()).sum::<usize>())}}
struct Current{reads:Arc<dependency_reads::ReadNode>,license:MacroLicense}
pub(super) struct ChildResult {pub key:[u8;32],pub effect:[u8;32],current:RwLock<Current>,pub license_budget:usize}
impl ChildResult {
    pub fn restore(effect:[u8;32],reads:Arc<dependency_reads::ReadNode>,license:MacroLicense)->Option<Arc<Self>>{
        let serial=RESULT_SLOTS.fetch_update(Ordering::Relaxed,Ordering::Relaxed,|id|id.checked_add(1)).ok()?;
        let mut hash=Sha256::new();hash.update(b"ordered-child-runtime-result-slot-v1");hash.update(serial.to_le_bytes());
        let license_budget=license.bytes()+4096;
        Some(Arc::new(Self{key:hash.finalize().into(),effect,current:RwLock::new(Current{reads,license}),license_budget}))
    }
    pub fn current(&self)->Arc<dependency_reads::ReadNode>{Arc::clone(&self.current.read().unwrap().reads)}
    pub fn license(&self)->MacroLicense{self.current.read().unwrap().license.clone()}
    fn rebind(&self,node:Arc<dependency_reads::ReadNode>,license:MacroLicense)->bool{
        let mut current=self.current.write().unwrap();
        // Existing parent residency was charged for this retained closure. A
        // larger replacement must take ordinary derivation/admission instead.
        if node.charge>current.reads.charge||license.bytes()>self.license_budget{return false;}*current=Current{reads:node,license};true
    }
}
#[derive(Clone)]
pub(super) struct Recipe {pub path:PathBuf,pub writes:Vec<(String,Option<Macro>)>,pub directories:Vec<FileDirChange>,pub result:Arc<ChildResult>,pub charge:usize}
pub(super) struct Frame {pub macros:usize,pub directories:usize,pub recipes:Vec<Recipe>,pub charge:usize,pub supported:bool}
impl Frame {pub fn new(macros:usize,directories:usize)->Self{Self{macros,directories,recipes:Vec::new(),charge:0,supported:true}}}
pub(super) struct Outcome {pub effect:[u8;32],pub reads:Arc<dependency_reads::ReadNode>,pub license:MacroLicense}
pub(super) fn directory_identity(project:&Path,dirs:&[PathBuf],defs:&[Macro])->[u8;32]{
    let mut hash=Sha256::new();hash.update(b"ordered-file-dir-license-v2");
    for(path,definition)in dirs.iter().zip(defs){let relative=path.strip_prefix(project);hash.update([u8::from(relative.is_err())]);let name=relative.unwrap_or(path).to_string_lossy();hash.update((name.len()as u64).to_le_bytes());hash.update(name.as_bytes());hash.update(macro_hash("FILE_DIR",definition));}hash.finalize().into()
}
pub(super) fn renewed_names(entry:&CachedUnit)->Option<Vec<String>>{
    if entry.child_recipes.is_empty(){return entry.macro_dependencies.as_ref().map(|names|names.to_vec());}
    let direct=entry.direct_macro_dependencies.as_deref()?;let reads=MacroReads::default();let scope=reads.begin();reads.import(Some(direct));
    for recipe in entry.child_recipes.iter(){for(name,_)in &recipe.writes{reads.write(name);}let license=recipe.result.license();reads.import(license.names.as_deref());}reads.end(scope)
}
impl<P:SourceProvider> Context<'_,P>{
    pub(super) fn visit(&mut self,path:PathBuf){
        let path=normalize(path);let start=self.reads.len();let macro_boundary=self.macro_reads.begin_child();
        let transition=self.recipe_frames.last().filter(|frame|frame.supported).and_then(|frame|{
            let writes=&self.macro_changes[frame.macros..];let directories=&self.file_dir_changes[frame.directories..];
            let charge=256+path.as_os_str().len()*2+writes.iter().map(|(name,value)|name.len()+96+value.as_ref().map_or(0,|value|value.replacement.len()+value.parameters.as_ref().map_or(0,|names|names.iter().map(|name|name.len()+32).sum()))).sum::<usize>()
                +directories.iter().map(|dir|match dir{FileDirChange::Push(path,value)=>128+path.as_os_str().len()*2+value.replacement.len(),FileDirChange::Pop=>32}).sum::<usize>();
            let live=self.recipe_frames.iter().fold(0usize,|bytes,frame|bytes.saturating_add(frame.charge));
            (self.recipe_frames.len()<=64&&live.saturating_add(charge)<=8*1024*1024&&frame.charge.saturating_add(charge)<=2*1024*1024&&frame.recipes.len()<1024).then(||(writes.to_vec(),directories.to_vec(),charge))
        });
        self.recipe_frames.push(Frame::new(self.macro_changes.len(),self.file_dir_changes.len()));
        self.last_unit_outcome=None;self.visit_inner(path.clone());
        self.macro_reads.end_child(macro_boundary);
        self.recipe_frames.pop();
        let outcome=self.last_unit_outcome.take();
        let live=self.recipe_frames.iter().fold(0usize,|bytes,frame|bytes.saturating_add(frame.charge));
        if let Some(frame)=self.recipe_frames.last_mut(){
            if let (Some((writes,directories,charge)),Some(outcome))=(transition,outcome){
                let Some(result)=ChildResult::restore(outcome.effect,outcome.reads,outcome.license) else{frame.supported=false;return;};
                let charge=charge.saturating_add(result.license_budget);
                if live.saturating_add(charge)>8*1024*1024||frame.charge.saturating_add(charge)>2*1024*1024{frame.supported=false;return;}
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
            let mut macros=self.macros.clone();for(name,value)in &recipe.writes{macros.set(name.clone(),value.clone());}
            let mut output=PreprocessedProject::default();output.file_dirs=self.output.file_dirs.clone();
            let mut definitions=self.file_dir_definitions.clone();
            for change in &recipe.directories{match change{FileDirChange::Push(path,value)=>{output.file_dirs.push(path.clone());definitions.push(value.clone());},FileDirChange::Pop=>{output.file_dirs.pop();definitions.pop();}}}
            let license=recipe.result.license();
            let current=dependency_digest(license.names.as_deref(),&macros,macros.digest(),directory_identity(&self.project_dir,&output.file_dirs,&definitions));
            let green=self.cache.as_deref_mut().and_then(|cache|cache.include_queries.result_green(&recipe.result,current));
            if green==Some(true){continue;}
            if green.is_none()&&license.expected==current{
                let provider=self.provider;
                let reads=recipe.result.current();
                if self.cache.as_deref_mut().is_some_and(|cache|cache.include_queries.observe_missing_sources(&reads,|path|provider.fingerprint(path))
                    &&cache.include_queries.result_green(&recipe.result,current)==Some(true)){continue;}
            }
            let cache=self.cache.take();
            let mut fork=Context{provider:self.provider,cache,output,origin_builder:Some(SourceMapBuilder::default()),expanded:ExpansionWriter::default(),stack:self.stack.clone(),output_line:1,macros,macro_reads:MacroReads::default(),file_dir_changes:Vec::new(),file_dir_definitions:definitions,project_dir:self.project_dir.clone(),manifest_lines:Vec::new(),reads:Default::default(),macro_changes:Vec::new(),recipe_frames:Vec::new(),last_unit_outcome:None,literal_receipts:BTreeMap::new(),emissions:unit_emissions::Emissions::default()};
            // The wrapper deliberately has no parent frame: this demand cannot
            // mutate the caller's recipe inventory or emitted output.
            fork.recipe_frames.push(Frame::new(0,0));fork.visit_inner(recipe.path.clone());let outcome=fork.last_unit_outcome.take();self.cache=fork.cache.take();
            let Some(outcome)=outcome else{return false;};if outcome.effect!=recipe.result.effect{return false;}
            let previous_reads=recipe.result.current();let previous_license=recipe.result.license();
            let same_license=previous_license.expected==outcome.license.expected&&previous_license.names==outcome.license.names;
            // Ordinary execution above has validated the current child effect
            // and its observations. Fresh runtime slots are not durable source
            // changes: keep the already-owned read tree when its complete
            // observed source inventory and exact macro license are unchanged.
            let unchanged=same_license&&(Arc::ptr_eq(&previous_reads,&outcome.reads)||previous_reads.same_sources(&outcome.reads));
            let changed=!unchanged;
            if changed&&!recipe.result.rebind(outcome.reads,outcome.license){return false;}
            if let Some(cache)=self.cache.as_deref_mut(){cache.include_queries.refresh_result(&recipe.result);if changed{cache.child_rebindings=cache.child_rebindings.saturating_add(1);}}
        }true
    }
}
