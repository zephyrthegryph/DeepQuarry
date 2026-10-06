//! Frozen physical declaration inputs, demanded by exact owner and member.
//! The snapshot shares pinned columns; no class/procedure namespace is decoded
//! during construction. Later physical allocation cannot alter these inputs.
use super::*;
use std::cell::RefCell;
struct Cache {
    parents:HashMap<String,(Option<Option<String>>,dm_work::retained_memory::AllocationReservation)>,
    parent_account:Arc<dm_work::retained_memory::AllocationAccount>,
    parent_demands:usize,parent_hits:usize,
    lists:HashMap<u32,Arc<HashMap<String,u32>>>,
    rows:HashMap<u32,Arc<ProcMetadata>>,
    bytes:usize,
    list_demands:usize,
    metadata_demands:usize,
}
pub(super) struct Source {
    image:dm_output::wire_image::WireImageBuilder,
    classes:ClassPaths,
    cache:RefCell<Cache>,
}
impl Source {
    const LIMIT:usize=8*1024*1024;
    pub(super) fn new(image:dm_output::wire_image::WireImageBuilder,classes:ClassPaths)->Self {
        Self{image,classes,cache:RefCell::new(Cache{parents:HashMap::new(),parent_account:Arc::default(),parent_demands:0,parent_hits:0,lists:HashMap::new(),rows:HashMap::new(),bytes:0,list_demands:0,metadata_demands:0})}
    }
    pub(super) fn parent(&self,owner:&str)->Result<Option<Option<String>>,String> {
        // This Source owns one immutable class/string snapshot. Successful
        // positive and negative parent answers remain exact for its lifetime;
        // a later physical emission cannot mutate the captured source.
        {let mut cache=self.cache.borrow_mut();if let Some(value)=cache.parents.get(owner).map(|(value,_)|value.clone()){cache.parent_hits+=1;return Ok(value);}cache.parent_demands+=1;}
        let value=if let Some(id)=self.classes.get(owner)?{
            let row=self.image.class(id as usize).map_err(|e|e.to_string())?;
            let parent=row.parent_class_id() as usize;
            let value=if parent<self.image.class_count(){
                let row=self.image.class(parent).map_err(|e|e.to_string())?;
                self.image.string_value(row.path_string_id()).map_err(|e|e.to_string())?
                    .map(|bytes|String::from_utf8(bytes.to_vec())).transpose().map_err(|e|e.to_string())?
            }else{None};Some(value)
        }else{None};
        let charge=owner.len().saturating_add(value.as_ref().and_then(Option::as_ref).map_or(0,String::capacity)).saturating_add(512);
        if self.make_room(charge){let mut cache=self.cache.borrow_mut();if let Some(lease)=cache.parent_account.try_reserve(charge,Self::LIMIT){cache.parents.insert(owner.to_owned(),(value.clone(),lease));}else{cache.bytes=cache.bytes.saturating_sub(charge);}}
        Ok(value)
    }
    fn make_room(&self,charge:usize)->bool {
        if charge>Self::LIMIT{return false;}
        let mut cache=self.cache.borrow_mut();
        if cache.bytes.saturating_add(charge)>Self::LIMIT {cache.parents.clear();cache.lists.clear();cache.rows.clear();cache.bytes=0;}
        cache.bytes+=charge;true
    }
    pub(super) fn value(&self,key:&Named)->Result<Option<Arc<ProcMetadata>>,String> {
        let Some(id)=self.classes.get(&key.0)?else{return Ok(None)};
        let class=self.image.class(id as usize).map_err(|e|e.to_string())?;
        let list=class.lists_and_procs[usize::from(!key.2)];
        if list==0xffff{return Ok(None);}
        let cached=self.cache.borrow().lists.get(&list).cloned();
        let members=if let Some(members)=cached {members}else {
            self.cache.borrow_mut().list_demands+=1;
            let ids=self.image.list_words(list).map_err(|e|e.to_string())?;
            let mut members=HashMap::new();
            for id in ids {
                let proc=self.image.proc(id as usize).map_err(|e|e.to_string())?;
                if let Some(bytes)=self.image.string_value(proc.strings[0]).map_err(|e|e.to_string())? {
                    let path=std::str::from_utf8(&bytes).map_err(|e|e.to_string())?;
                    members.insert(path.rsplit('/').next().unwrap_or("").to_owned(),id);
                }
            }
            let charge=members.capacity().saturating_mul(96).saturating_add(members.keys().map(|key|key.capacity()).sum::<usize>());
            let members=Arc::new(members);
            if self.make_room(charge){self.cache.borrow_mut().lists.insert(list,Arc::clone(&members));}
            members
        };
        let Some(id)=members.get(&key.1).copied()else{return Ok(None)};
        drop(members);
        if let Some(value)=self.cache.borrow().rows.get(&id).cloned(){return Ok(Some(value));}
        let proc=self.image.proc(id as usize).map_err(|e|e.to_string())?;
        self.cache.borrow_mut().metadata_demands+=1;
        let value=Arc::new(proc_metadata(&[],Some((&self.image,&proc)))?.0);
        let charge=rmp_serde::to_vec_named(value.as_ref()).map_err(|e|e.to_string())?.len().saturating_mul(4).saturating_add(512);
        if self.make_room(charge){self.cache.borrow_mut().rows.insert(id,Arc::clone(&value));}
        Ok(Some(value))
    }
}

impl Drop for Source {
    fn drop(&mut self){if std::env::var_os("DM_BUILD_TRACE").is_some(){
        let cache=self.cache.get_mut();
        eprintln!("DM_BUILD_TRACE invocation native namespace: mode=demand list_roots={} proc_rows={} cached_bytes={} parent_demands={} parent_hits={}",cache.list_demands,cache.metadata_demands,cache.bytes,cache.parent_demands,cache.parent_hits);
    }}
}
