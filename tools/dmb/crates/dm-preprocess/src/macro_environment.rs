//! Persistent macro scopes shared by ordered include transitions.
//!
//! Updating one definition copies only the ordered tree path. Definitions are
//! shared independently, so capturing an include entry scope never clones every
//! replacement string. The public project result is materialized once.
use super::{macro_hash, xor_digest, Macro};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::cell::RefCell;
use std::collections::BTreeSet;

pub(crate) trait MacroLookup {
    fn observe_location(&self) {}
    fn get_key_value(&self, name: &str) -> Option<(&String, &Macro)>;
    fn get(&self, name: &str) -> Option<&Macro> {
        self.get_key_value(name).map(|(_, value)| value)
    }
    fn contains_key(&self, name: &str) -> bool { self.get(name).is_some() }
}
impl MacroLookup for BTreeMap<String, Macro> {
    fn get_key_value(&self, name: &str) -> Option<(&String, &Macro)> {
        BTreeMap::get_key_value(self, name)
    }
}

struct Definition {
    name: String,
    value: Macro,
    hash: [u8; 32],
}

#[derive(Default)]
struct SnapshotBacking;
#[derive(Clone, Default)]
pub(crate) struct MacroEnvironment {
    definitions: im::OrdMap<String, Arc<Definition>>,
    digest: [u8; 32],
    bytes:usize,
    backing:Arc<SnapshotBacking>,
}
fn definition_bytes(name:&str,value:&Macro)->usize{512+name.len()*2+value.replacement.capacity()+value.parameters.as_ref().map_or(0,|parameters|parameters.capacity()*std::mem::size_of::<String>()+parameters.iter().map(|name|name.capacity()).sum::<usize>())}
impl MacroEnvironment {
    pub fn set(&mut self, name: String, value: Option<Macro>) {
        if self.definitions.get(&name).map(|definition|&definition.value)==value.as_ref(){return;}
        // Runtime allocation ownership only: mutation starts a distinct shared
        // snapshot backing. This token never enters semantic keys or output.
        self.backing=Arc::new(SnapshotBacking);
        if let Some(old) = self.definitions.remove(&name) {
            xor_digest(&mut self.digest, old.hash);
            self.bytes=self.bytes.saturating_sub(definition_bytes(&old.name,&old.value));
        }
        if let Some(value) = value {
            self.bytes=self.bytes.saturating_add(definition_bytes(&name,&value));
            let hash = macro_hash(&name, &value);
            xor_digest(&mut self.digest, hash);
            self.definitions.insert(name.clone(), Arc::new(Definition { name, value, hash }));
        }
    }
    pub fn resident_bytes(&self)->usize{self.bytes+160}
    pub fn snapshot_registration(&self)->dm_work::retained_memory::RetainedRegistration{
        let mut ledger=dm_work::retained_memory::RetainedMemoryLedger::new();
        ledger.add_shared(Arc::as_ptr(&self.backing),self.resident_bytes());
        ledger.add_owned(std::mem::size_of::<Self>()+128);
        ledger.into_registration()
    }
    pub fn digest(&self) -> [u8; 32] { self.digest }
    pub fn hash(&self, name: &str) -> Option<&[u8; 32]> {
        self.definitions.get(name).map(|value| &value.hash)
    }
    pub fn materialize(&self) -> BTreeMap<String, Macro> {
        self.definitions.iter().map(|(name, value)| (name.clone(), value.value.clone())).collect()
    }
}
impl MacroLookup for MacroEnvironment {
    fn get_key_value(&self, name: &str) -> Option<(&String, &Macro)> {
        self.definitions.get(name).map(|value| (&value.name, &value.value))
    }
}

/// One semantic read recorder for nested expansion queries. An absent name is
/// a read too: adding that macro can change an otherwise unchanged expansion.
#[derive(Default)]
pub(crate) struct MacroReads { state: RefCell<ReadState> }
#[derive(Default)]
struct ReadState { frames:Vec<ReadFrame>, barriers:Vec<usize>, bytes:usize }
#[derive(Default)]
struct ReadFrame { names:BTreeSet<String>, direct:BTreeSet<String>, written:BTreeSet<String>, bytes:usize, full:bool, direct_full:bool, location:bool }
impl MacroReads {
    pub fn begin(&self)->Option<usize>{
        let mut state=self.state.borrow_mut();
        if state.frames.len()>=64 || state.bytes.saturating_add(1024)>8*1024*1024-16*1024 {for frame in &mut state.frames{frame.full=true;frame.direct_full=true;}return None;}
        let index=state.frames.len();state.bytes+=1024;state.frames.push(ReadFrame{bytes:1024,..Default::default()});Some(index)
    }
    pub fn end(&self,index:Option<usize>)->Option<Vec<String>>{self.end_partitioned(index).0}
    pub fn end_partitioned(&self,index:Option<usize>)->(Option<Vec<String>>,Option<Vec<String>>){
        let Some(index)=index else{return(None,None);};let mut state=self.state.borrow_mut();
        assert_eq!(state.frames.len(),index+1,"macro read scopes must close in authored order");
        let frame=state.frames.pop().expect("macro scope exists");state.bytes-=frame.bytes;
        (if frame.full{None}else{Some(frame.names.into_iter().collect())},if frame.direct_full{None}else{Some(frame.direct.into_iter().collect())})
    }
    pub fn begin_child(&self)->Option<usize>{let mut state=self.state.borrow_mut();if state.barriers.len()>=64{for frame in &mut state.frames{frame.direct_full=true;}return None;}let index=state.barriers.len();let start=state.frames.len();state.barriers.push(start);Some(index)}
    pub fn location_sensitive(&self,index:Option<usize>)->bool{let state=self.state.borrow();index.and_then(|index|state.frames.get(index)).is_none_or(|frame|frame.location||frame.direct_full)}
    fn observe_location(&self){let mut state=self.state.borrow_mut();let first=state.barriers.last().copied().unwrap_or(0);for frame in state.frames.iter_mut().skip(first){frame.location=true;}}
    pub fn end_child(&self,index:Option<usize>){if let Some(index)=index{let mut state=self.state.borrow_mut();assert_eq!(state.barriers.len(),index+1);state.barriers.pop();}}
    fn record(&self,name:&str,imported:bool){
        let mut state=self.state.borrow_mut();let direct_start=state.barriers.last().copied().unwrap_or(0);let ReadState{frames,bytes,..}=&mut *state;
        for(index,frame)in frames.iter_mut().enumerate() {
            if frame.written.contains(name){continue;}
            for direct in [false,true]{
                if direct&&(imported||index<direct_start){continue;}
                let(full,names)=if direct{(&mut frame.direct_full,&mut frame.direct)}else{(&mut frame.full,&mut frame.names)};
                if *full||names.contains(name){continue;}let charge=name.len().saturating_add(128);
                if names.len()>=8192||bytes.saturating_add(charge)>8*1024*1024-16*1024{*full=true;continue;}
                names.insert(name.to_owned());frame.bytes+=charge;*bytes+=charge;
            }
        }
    }
    pub fn write(&self,name:&str){
        let mut state=self.state.borrow_mut();let ReadState{frames,bytes,..}=&mut *state;
        for frame in frames{
            if (frame.full&&frame.direct_full)||frame.written.contains(name){continue;}
            let charge=name.len().saturating_add(128);
            if frame.written.len()>=8192||bytes.saturating_add(charge)>8*1024*1024-16*1024{frame.full=true;frame.direct_full=true;continue;}
            frame.written.insert(name.to_owned());frame.bytes+=charge;*bytes+=charge;
        }
    }
    pub fn import(&self,names:Option<&[String]>){
        if let Some(names)=names{for name in names{self.record(name,true);}}
        else{for frame in &mut self.state.borrow_mut().frames{frame.full=true;}}
    }
    pub fn lookup<'a>(&'a self,scope:&'a MacroEnvironment)->RecordingLookup<'a>{RecordingLookup{scope,reads:self}}
}
pub(crate) struct RecordingLookup<'a>{scope:&'a MacroEnvironment,reads:&'a MacroReads}
impl MacroLookup for RecordingLookup<'_>{
    fn observe_location(&self){self.reads.observe_location();}
    fn get_key_value(&self,name:&str)->Option<(&String,&Macro)>{
        self.reads.record(name,false);self.scope.get_key_value(name)
    }
}
