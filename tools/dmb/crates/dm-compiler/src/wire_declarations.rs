//! Generation-local physical declaration projection. Semantic meaning lives in
//! semantic_declarations; this index only resolves current variable table IDs.
use super::*;
use std::cell::RefCell;
#[derive(Default)]
struct Index { classes:HashMap<u32,ClassFields>, producer:Option<std::sync::Weak<std::sync::Mutex<canonical::BindingReceiptFrontier>>>, bytes:usize, dynamic_pointer:usize, dynamic_len:usize, constructors:u32, authored_constructors:u32 }
struct ClassFields { list:u32, words:usize, list_source:Option<dm_output::typed_table::RowLicense>, names:Vec<(dm_output::typed_table::RowLicense,dm_output::assembly::StringValueLicense)>, fields:HashMap<String,(u32,u32,u8)>, charge:usize }
impl ClassFields {
    // This complete name directory includes ignored duplicates and absent
    // names. Every producer row/name that could change lookup is guarded.
    fn accepts(&self,image:&impl AssemblyImage)->bool{
        (self.list==0xffff||self.list_source.as_ref().is_some_and(|source|image.accepts_list_row(source)))
            &&self.names.iter().all(|(row,name)|image.accepts_variable_row(row)&&image.accepts_string_value(name))
    }
}
thread_local! {static INDEX:RefCell<Index>=RefCell::new(Index::default());}
pub(super) struct Generation;
impl Drop for Generation {fn drop(&mut self) {INDEX.with(|index|*index.borrow_mut()=Index::default());}}
pub(super) fn begin()->Generation {INDEX.with(|index|*index.borrow_mut()=Index::default());Generation}
/// Address lookup only; the current producer's reconciliation is the authority.
pub(super) fn attach_producer(producer:&Arc<std::sync::Mutex<canonical::BindingReceiptFrontier>>){INDEX.with(|index|index.borrow_mut().producer=Some(Arc::downgrade(producer)));}
pub(super) fn local(dmb:&impl AssemblyImage,class:u32,name:&str)->Result<Option<(u32,u32)>,String> {
    Ok(local_fields(dmb,class,name)?.map(|(id,flags,_)|(id,flags)))
}
/// Kind is a consumed producer observation, not a second lookup cache. Old
/// complete directories without that facet demand the exact current row.
pub(super) fn local_kind(dmb:&impl AssemblyImage,class:u32,name:&str)->Result<Option<(u32,u32,u8)>,String>{
    match local_fields(dmb,class,name)?{Some((id,flags,kind))=>Ok(Some((id,flags,match kind{Some(kind)=>kind,None=>dmb.variable(id as usize).map_err(|error|error.to_string())?.kind}))),None=>Ok(None)}
}
fn local_fields(dmb:&impl AssemblyImage,class:u32,name:&str)->Result<Option<(u32,u32,Option<u8>)>,String> {
    let producer=INDEX.with(|index|index.borrow().producer.as_ref().and_then(std::sync::Weak::upgrade));
    if let Some(producer)=producer{if let Some(found)=producer.lock().unwrap_or_else(|error|error.into_inner()).local_kind(dmb,class,name)?{return Ok(found);}}
    let owner=dmb.class(class as usize).map_err(|error|error.to_string())?;
    let list=owner.lists_and_procs[4];let words=if list==0xffff{0}else{dmb.list_len(list).map_err(|error|error.to_string())?};
    INDEX.with(|index| {
        let mut index=index.borrow_mut();
        if let Some(fields)=index.classes.get(&class) {
            if fields.list==list&&fields.words==words&&fields.accepts(dmb) {return Ok(fields.fields.get(name).map(|&(id,flags,kind)|(id,flags,Some(kind))));}
        }
        if let Some(old)=index.classes.remove(&class) {index.bytes=index.bytes.saturating_sub(old.charge);}
        let mut fields=HashMap::new();let mut names=Vec::new();let list_source=if list==0xffff{None}else{dmb.list_row_license(list as usize)};let mut complete=list==0xffff||list_source.is_some();let mut charge=128usize;
        for (variable,flags) in dmb.class_variable_declarations(class as usize).map_err(|error|error.to_string())?.unwrap_or_default() {
            let row=dmb.variable(variable as usize).map_err(|error|error.to_string())?;
            let bytes=dmb.string_value(row.name).map_err(|error|error.to_string())?.ok_or("variable name missing")?;
            let name=std::str::from_utf8(&bytes).map_err(|error|error.to_string())?;
            charge=charge.saturating_add(name.len()+80);fields.entry(name.to_owned()).or_insert((variable,flags,row.kind));
            if complete{match (dmb.variable_row_license(variable as usize),dmb.string_value_license(row.name)){
                (Some(row),Some(value))=>{let extra=value.retained_bytes()+128+2*std::mem::size_of::<(dm_output::typed_table::RowLicense,dm_output::assembly::StringValueLicense)>();if charge.saturating_add(extra)>16*1024*1024{complete=false;names.clear();}else{charge=charge.saturating_add(extra);names.push((row,value));}},
                _=>{complete=false;names.clear();},
            }}
        }
        let result=fields.get(name).map(|&(id,flags,kind)|(id,flags,Some(kind)));
        // Include vector capacity and marker allocations in the same existing
        // bounded generation index; unknown/native producers rebuild exactly.
        charge=charge.saturating_add(names.capacity()*std::mem::size_of::<(dm_output::typed_table::RowLicense,dm_output::assembly::StringValueLicense)>());
        if complete&&charge<=16*1024*1024 {
            if index.bytes.saturating_add(charge)>16*1024*1024 {index.classes.clear();index.bytes=0;}
            index.bytes+=charge;index.classes.insert(class,ClassFields {list,words,list_source,names,fields,charge});
        }
        Ok(result)
    })
}
pub(super) fn inherited(dmb:&impl AssemblyImage,mut class:u32,name:&str)->Result<Option<(u32,u32)>,String> {
    let mut visited=HashSet::new();
    while class!=0xffff&&visited.insert(class) {
        if let Some(variable)=local(dmb,class,name)? {return Ok(Some(variable));}
        class=dmb.class(class as usize).map_err(|error|error.to_string())?.parent_class_id();
    }
    Ok(None)
}
pub(super) fn builtin_field(dmb:&impl AssemblyImage,mut class:u32,name:&str)->Result<bool,String> {
    let mut visited=HashSet::new();
    while class!=0xffff&&visited.insert(class) {
        let owner=dmb.class(class as usize).map_err(|error|error.to_string())?;
        let bytes=dmb.string_value(owner.path_string_id()).map_err(|error|error.to_string())?.ok_or("builtin owner path missing")?;
        let path=std::str::from_utf8(&bytes).map_err(|error|error.to_string())?;
        if builtin_field_names(path).contains(&name) {return Ok(true);}
        class=owner.parent_class_id();
    }
    Ok(false)
}

/// Constructor ordinals are a prefix fold, not a repeated scan of all previous
/// initializers. A cloned/replaced vector starts a new cursor automatically.
pub(super) fn constructor_counts(assignments:&[PendingDynamic])->(u32,u32) {
    INDEX.with(|index| {
        let mut index=index.borrow_mut();
        let pointer=assignments.as_ptr() as usize;
        if pointer!=index.dynamic_pointer||assignments.len()<index.dynamic_len {
            index.dynamic_pointer=pointer;index.dynamic_len=0;index.constructors=0;index.authored_constructors=0;
        }
        for assignment in &assignments[index.dynamic_len..] {
            if assignment.owner.is_none()&&assignment.expression.starts_with("new ") {
                index.constructors+=1;
                if !assignment.name.starts_with("__dm_static_") {index.authored_constructors+=1;}
            }
        }
        index.dynamic_len=assignments.len();(index.authored_constructors,index.constructors)
    })
}
