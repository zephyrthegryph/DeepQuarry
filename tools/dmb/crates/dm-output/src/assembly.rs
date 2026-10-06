//! One typed assembly contract for decoded and addressed physical images.
use byond_dmb::dmb::*;
use std::io;
macro_rules! sections {
    ($macro:ident) => {$macro! {
        header,header_mut,Header; dimensions,dimensions_mut,[u16;3];

        variable_footer,variable_footer_mut,u32; world,world_mut,World;
    }};
}
macro_rules! declare {($( $get:ident,$set:ident,$ty:ty; )*)=>{$(fn $get(&self)->&$ty;fn $set(&mut self)->&mut $ty;)*};}
macro_rules! native {($( $get:ident,$set:ident,$ty:ty; )*)=>{$(fn $get(&self)->&$ty {&self.$get}fn $set(&mut self)->&mut $ty {&mut self.$get})*};}
macro_rules! physical {($( $get:ident,$set:ident,$ty:ty; )*)=>{$(fn $get(&self)->&$ty {&self.metadata.$get}fn $set(&mut self)->&mut $ty {self.revoke_scalar_section(stringify!($get));&mut self.metadata.$get})*};}
/// Current immutable variable/procedure/string prefixes used by semantic
/// declaration producers. Exact owner/list pointers are checked separately.
#[derive(Clone)]
pub struct BindingPrefixLicense {variables:crate::typed_table::PrefixLicense,procs:crate::typed_table::PrefixLicense,strings:crate::typed_table::PrefixLicense}
/// Runtime exact value witness; shared ownership forces COW on later writes.
/// Allocation addresses never enter serialized semantic/output identity.
#[derive(Clone)]
pub struct StringValueLicense{id:u32,value:byond_dmb::shared_bytes::SharedBytes}
impl StringValueLicense{pub fn retained_bytes(&self)->usize{std::mem::size_of::<Self>()+self.value.allocation().1}}
pub trait AssemblyImage {
    fn class_inherits_source(&self,_class:u32,_path:&[u8])->io::Result<Option<bool>>{Ok(None)}
    fn wire_builder(&self)->Option<&crate::wire_image::WireImageBuilder> {None}
    fn wire_builder_mut(&mut self)->Option<&mut crate::wire_image::WireImageBuilder> {None}
    sections!(declare);
    fn grid(&self)->io::Result<&Vec<GridRun>>;
    fn grid_mut(&mut self)->io::Result<&mut Vec<GridRun>>;
    fn grid_count(&self)->usize;
    fn grid_rows(&self,start:usize,end:usize)->io::Result<Vec<GridRun>>;
    fn grid_row(&self,index:usize)->io::Result<GridRun>{self.grid_rows(index,index.checked_add(1).ok_or_else(||io::Error::other("grid index overflow"))?)?.pop().ok_or_else(||io::Error::other("grid missing"))}
    fn append_grid(&mut self,row:GridRun)->io::Result<()>;
    fn set_grid(&mut self,index:usize,row:GridRun)->io::Result<()>;
    fn clear_grid(&mut self)->io::Result<()>;
    fn mobs(&self)->io::Result<&Vec<MobType>>;
    fn mobs_mut(&mut self)->io::Result<&mut Vec<MobType>>;
    fn mob_count(&self)->usize;
    fn first_mob_record(&self,class:u32)->io::Result<Option<usize>>{linear_mob_record(self,class)}
    fn mob_rows(&self,start:usize,end:usize)->io::Result<Vec<MobType>>;
    fn mob_row(&self,index:usize)->io::Result<MobType>{self.mob_rows(index,index.checked_add(1).ok_or_else(||io::Error::other("mob index overflow"))?)?.pop().ok_or_else(||io::Error::other("mob missing"))}
    fn append_mob(&mut self,row:MobType)->io::Result<()>;
    fn set_mob(&mut self,index:usize,row:MobType)->io::Result<()>;
    fn clear_mob(&mut self)->io::Result<()>;
    fn map_objects(&self)->io::Result<&Vec<MapObject>>;
    fn map_objects_mut(&mut self)->io::Result<&mut Vec<MapObject>>;
    fn map_object_count(&self)->usize;
    fn map_object_rows(&self,start:usize,end:usize)->io::Result<Vec<MapObject>>;
    fn map_object_row(&self,index:usize)->io::Result<MapObject>{self.map_object_rows(index,index.checked_add(1).ok_or_else(||io::Error::other("map_object index overflow"))?)?.pop().ok_or_else(||io::Error::other("map_object missing"))}
    fn append_map_object(&mut self,row:MapObject)->io::Result<()>;
    fn set_map_object(&mut self,index:usize,row:MapObject)->io::Result<()>;
    fn clear_map_object(&mut self)->io::Result<()>;
    fn resources(&self)->io::Result<&Vec<ResourceRef>>;
    fn resources_mut(&mut self)->io::Result<&mut Vec<ResourceRef>>;
    fn resource_count(&self)->usize;
    fn resource_rows(&self,start:usize,end:usize)->io::Result<Vec<ResourceRef>>;
    fn resource_row(&self,index:usize)->io::Result<ResourceRef>{self.resource_rows(index,index.checked_add(1).ok_or_else(||io::Error::other("resource index overflow"))?)?.pop().ok_or_else(||io::Error::other("resource missing"))}
    fn append_resource(&mut self,row:ResourceRef)->io::Result<()>;
    fn set_resource(&mut self,index:usize,row:ResourceRef)->io::Result<()>;
    fn clear_resource(&mut self)->io::Result<()>;
    fn clear_map_objects(&mut self)->io::Result<()>{self.clear_map_object()}
    fn replace_resources(&mut self,rows:Vec<ResourceRef>)->io::Result<()>;
    fn proc_references(&self)->io::Result<&Vec<u32>>;
    fn proc_references_mut(&mut self)->io::Result<&mut Vec<u32>>;
    fn instances(&self)->io::Result<&Vec<Instance>>;
    fn instances_mut(&mut self)->io::Result<&mut Vec<Instance>>;
    fn reference_count(&self)->usize;
    fn instance_count(&self)->usize;
    fn reference_rows(&self,start:usize,end:usize)->io::Result<Vec<u32>>;
    fn instance_rows(&self,start:usize,end:usize)->io::Result<Vec<Instance>>;
    fn instance_row(&self,index:usize)->io::Result<Instance>{self.instance_rows(index,index.checked_add(1).ok_or_else(||io::Error::other("instance index overflow"))?)?.pop().ok_or_else(||io::Error::other("instance missing"))}
    fn append_reference(&mut self,row:u32)->io::Result<()>;
    fn set_reference(&mut self,index:usize,row:u32)->io::Result<()>;
    fn append_instance(&mut self,row:Instance)->io::Result<()>;
    fn set_instance(&mut self,index:usize,row:Instance)->io::Result<()>;

    /// Fallible owned value for demand-backed native assembly. The returned
    /// lease prevents eviction while borrowed bytes are being consumed.
    fn find_first_string(&self,bytes:&[u8],eligible:fn(u32)->bool)->io::Result<Option<u32>>{self.string_lookup_view()?.find_first(bytes,eligible)}
    fn string_lookup_view(&self)->io::Result<crate::string_lookup::LookupView>{crate::string_lookup::LookupView::from_rows(self.strings())}
    fn string_count(&self)->usize{self.strings().len()}
    fn string_value(&self,id:u32)->io::Result<Option<crate::string_snapshot::StringValue>>{Ok(self.strings().get(id as usize).cloned().map(|row|crate::string_snapshot::StringRow::resident(row,&Default::default()).value()))}
    fn string_row(&self,index:usize)->io::Result<DmString>{self.strings().get(index).cloned().ok_or_else(||io::Error::new(io::ErrorKind::InvalidInput,"string row out of bounds"))}
    fn strings(&self)->&Vec<DmString>;
    fn strings_mut(&mut self)->&mut Vec<DmString>;
    fn append_string(&mut self,row:DmString){self.strings_mut().push(row);}
    fn class_row_license(&self,_index:usize)->Option<crate::typed_table::RowLicense>{None}
    fn accepts_class_row(&self,_license:&crate::typed_table::RowLicense)->bool{false}
    fn binding_changes_checkpoint(&self)->Option<(crate::typed_table::RowChangeCheckpoint,crate::typed_table::RowChangeCheckpoint)>{None}
    fn binding_changes_since(&self,_checkpoint:&(crate::typed_table::RowChangeCheckpoint,crate::typed_table::RowChangeCheckpoint))->Option<(Vec<std::ops::Range<usize>>,Vec<std::ops::Range<usize>>)>{None}
    fn list_row_license(&self,_index:usize)->Option<crate::typed_table::RowLicense>{None}
    fn accepts_list_row(&self,_license:&crate::typed_table::RowLicense)->bool{false}
    fn variable_row_license(&self,_index:usize)->Option<crate::typed_table::RowLicense>{None}
    fn accepts_variable_row(&self,_license:&crate::typed_table::RowLicense)->bool{false}
    fn proc_row_license(&self,_index:usize)->Option<crate::typed_table::RowLicense>{None}
    fn accepts_proc_row(&self,_license:&crate::typed_table::RowLicense)->bool{false}
    fn string_value_license(&self,id:u32)->Option<StringValueLicense>{Some(StringValueLicense{id,value:self.string_row(id as usize).ok()?.data})}
    fn accepts_string_value(&self,license:&StringValueLicense)->bool{self.string_row(license.id as usize).is_ok_and(|row|row.data==license.value)}
    fn string_prefix_license(&self)->Option<crate::typed_table::PrefixLicense>{None}
    fn accepts_string_prefix(&self,_license:&crate::typed_table::PrefixLicense)->bool{false}
    fn binding_prefix_license(&self)->Option<BindingPrefixLicense>{None}
    fn accepts_binding_prefix(&self,_license:&BindingPrefixLicense)->bool{false}

    /// Exact row provenance, including sparse replacements. Native sources
    /// conservatively return None. Referenced string bytes remain separate inputs.
    fn proc_row_identity(&self,_index:usize)->io::Result<Option<String>> {Ok(None)}
    fn variable_row_identity(&self,_index:usize)->io::Result<Option<String>> {Ok(None)}
    /// Exact encoded words, word count and encoding width; not referenced rows.
    /// Immediate positive immutable backing proof. Unknown images retain the
    /// exact value path; callers separately guard future row-version validity.
    fn list_rows_share_source(&self,_left:u32,_right:u32)->io::Result<Option<bool>>{Ok(None)}
    fn list_reference_identity(&self,_id:u32)->io::Result<Option<ListReferenceIdentity>> {Ok(None)}
    /// Cheap immutable entry witness; resident rows use authenticated raw fallback.
    fn owner_entry_identity(&self,_id:u32)->io::Result<Option<ListReferenceIdentity>> {Ok(None)}
    fn physical_range_cursor(&self)->Option<crate::wire_image::PhysicalRangeCursor> {None}
    fn capture_physical_range(&mut self,_start:crate::wire_image::PhysicalRangeCursor)->io::Result<Option<crate::wire_image::RangeCaptureToken>> {Ok(None)}
    fn export_physical_range(&mut self,_start:crate::wire_image::PhysicalRangeCursor)->io::Result<Option<crate::wire_image::PhysicalRange>> {Ok(None)}
    fn append_physical_range(&mut self,_range:&crate::wire_image::PhysicalRange)->io::Result<bool> {Ok(false)}
    fn supports_typed_segments(&self)->bool {false}
    fn append_proc_source_segments(&mut self,_rows:Vec<crate::typed_table::TableSegment<Proc>>)->io::Result<std::ops::Range<usize>> {Err(io::Error::new(io::ErrorKind::Unsupported,"native typed segments"))}
    fn append_variable_source_segments(&mut self,_rows:Vec<crate::typed_table::TableSegment<Variable>>)->io::Result<std::ops::Range<usize>> {Err(io::Error::new(io::ErrorKind::Unsupported,"native typed segments"))}
    fn class_count(&self)->usize;
    fn class(&self,index:usize)->io::Result<Class>;
    fn class_mut(&mut self,index:usize)->io::Result<&mut Class>;
    fn append_class(&mut self,row:Class)->io::Result<u32>;
    fn replace_class(&mut self,index:usize,row:Class)->io::Result<()>;
    fn class_range(&self,start:usize,end:usize)->io::Result<Vec<Class>> {if start>end||end>self.class_count()||end-start>1024 {return Err(io::Error::new(io::ErrorKind::InvalidInput,"class range exceeds bound"));}(start..end).map(|index|self.class(index)).collect()}
    fn proc_count(&self)->usize;
    fn proc(&self,index:usize)->io::Result<Proc>;
    fn append_proc(&mut self,row:Proc)->io::Result<u32>;
    fn replace_proc(&mut self,index:usize,row:Proc)->io::Result<()>;
    fn variable_count(&self)->usize;
    fn variable(&self,index:usize)->io::Result<Variable>;
    fn append_variable(&mut self,row:Variable)->io::Result<u32>;
    fn replace_variable(&mut self,index:usize,row:Variable)->io::Result<()>;
    fn proc_range(&self,start:usize,end:usize)->io::Result<Vec<Proc>> {
        if start>end||end>self.proc_count()||end-start>1024 {return Err(io::Error::new(io::ErrorKind::InvalidInput,"procedure row range exceeds bound"));}
        (start..end).map(|index|self.proc(index)).collect()
    }
    fn variable_range(&self,start:usize,end:usize)->io::Result<Vec<Variable>> {
        if start>end||end>self.variable_count()||end-start>1024 {return Err(io::Error::new(io::ErrorKind::InvalidInput,"variable row range exceeds bound"));}
        (start..end).map(|index|self.variable(index)).collect()
    }
    fn visit_procedure_path_strings(&self,consume:&mut dyn FnMut(usize,u32)->io::Result<()>)->io::Result<()> {
        for start in (0..self.proc_count()).step_by(1024){for(offset,row)in self.proc_range(start,(start+1024).min(self.proc_count()))?.into_iter().enumerate(){if row.strings[0]!=0xffff{consume(start+offset,row.strings[0])?;}}}Ok(())
    }
    /// Complete actual physical prefix. Future authored allocation IDs are
    /// composed by compiler consumers and never installed into this producer.
    fn named_procedure_ids(&self)->io::Result<dm_store::AddressedMap<u32>>{crate::procedure_names::derive_native(self)}
    fn visit_procedure_constant_variables(&self,consume:&mut dyn FnMut(usize,u32)->io::Result<()>)->io::Result<()> {
        for start in (0..self.variable_count()).step_by(1024){for(offset,row)in self.variable_range(start,(start+1024).min(self.variable_count()))?.into_iter().enumerate(){if row.kind==38{consume(start+offset,row.value)?;}}}Ok(())
    }
    fn visit_class_value_lists(&self,consume:&mut dyn FnMut(u32)->io::Result<()>)->io::Result<()> {
        for start in (0..self.class_count()).step_by(1024){for row in self.class_range(start,(start+1024).min(self.class_count()))?{for id in [row.lists_and_procs[3],row.overrides]{if id!=0xffff{consume(id)?;}}}}Ok(())
    }
    fn append_initial_value(&mut self,class:u32,variable:u32,words:Vec<u32>)->io::Result<()> where Self:Sized {attach_initial_value(self,class,variable,words).map(|_|())}
    fn attach_variable_to_owner(&mut self,class:u32,variable:u32,flags:u32)->io::Result<()> where Self:Sized {attach_owner_variable(self,Some(class),variable,flags).map(|_|())}
    fn attach_variable_to_footer(&mut self,variable:u32,flags:u32)->io::Result<()> where Self:Sized {attach_footer_variable(self,variable,flags).map(|_|())}
    fn attach_proc_to_owner(&mut self,owner:Option<u32>,owner_path:&str,verb:bool,proc_index:u32)->io::Result<()> where Self:Sized {attach_owner_proc(self,owner,owner_path,verb,proc_index).map(|_|())}
    fn list_count(&self)->usize;
    fn list_words(&self,id:u32)->io::Result<ListWords>;
    fn append_list_copy(&mut self,id:u32)->io::Result<u32>{let words=self.list_words(id)?;self.append_list(words)}
    fn list_projection(&self,id:u32,schema:crate::list_projection::Schema)->io::Result<Vec<[u32;2]>> {crate::list_projection::derive(&self.list_words(id)?,schema)}
    fn observe_variable_pair_projection(&self,_id:u32)->io::Result<()>{Ok(())}
    fn variable_pair_append_parts(&self,_id:u32)->io::Result<Option<crate::wire_image::VariablePairAppendParts>>{Ok(None)}
    fn list_len(&self,id:u32)->io::Result<usize> {if let Some(words)=self.resident_list(id) {return Ok(words.len());}Ok(self.list_words(id)?.len())}
    fn list_range(&self,id:u32,start:usize,end:usize)->io::Result<Vec<u32>> {
        if start>end||end-start>1024 {return Err(io::Error::new(io::ErrorKind::InvalidInput,"list row range exceeds bound"));}
        if let Some(words)=self.resident_list(id) {return words.get(start..end).map(|words|words.to_vec()).ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"list row range out of bounds"));}
        let words=self.list_words(id)?;words.get(start..end).map(|words|words.to_vec()).ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"list row range out of bounds"))
    }

    fn resident_list(&self,id:u32)->Option<&ListWords>;
    fn list_mut(&mut self,id:u32)->io::Result<&mut ListWords>;
    /// Replace an entire row without demanding its obsolete addressed payload.
    fn replace_list_words(&mut self,id:u32,words:ListWords)->io::Result<()> {*self.list_mut(id)?=words;Ok(())}
    fn extend_list_words(&mut self,id:u32,added:&[u32],prepend:bool)->io::Result<()> {let words=self.list_mut(id)?;if prepend{for word in added.iter().rev(){words.insert(0,*word);}}else{words.extend_from_slice(added);}Ok(())}

    /// Sparse source-bound edits. Addressed images carry an immutable patch
    /// recipe; the decoded compatibility image preflights all witnesses first.
    fn relocate_list_words(&mut self,id:u32,sites:Vec<crate::wire_relocation::RelocationSite>)->io::Result<()> {
        if sites.is_empty(){return Ok(());}
        let width=if self.header().flags&0x4000_0000!=0{4}else{2};
        let words=self.list_words(id)?;
        let output=crate::wire_relocation::apply_word_sites(&words,width,sites)?;
        self.replace_list_words(id,output.into())
    }
    fn append_list(&mut self,words:ListWords)->io::Result<u32>;
    fn append_shared_list(&mut self,words:std::sync::Arc<[u32]>)->io::Result<u32> {self.append_list(words.into())}
    fn append_code_handle(&mut self,_handle:crate::wire_image::VerifiedCodeHandle)->io::Result<u32> {
        Err(io::Error::new(io::ErrorKind::Unsupported,"native assembly requires materialized code"))
    }
    fn relink_code_handle(&self,_handle:&crate::wire_image::VerifiedCodeHandle,_plan:&crate::wire_relocation::RelocationPlan)->io::Result<crate::wire_image::VerifiedCodeHandle> {
        Err(io::Error::new(io::ErrorKind::Unsupported,"native assembly requires materialized code"))
    }
    fn allocation_counts(&self)->Option<crate::object_directory::AllocationCounts> {Some(crate::object_directory::AllocationCounts {
        strings:self.string_count().try_into().ok()?,variables:self.variable_count().try_into().ok()?,lists:self.list_count().try_into().ok()?,
        procedures:self.proc_count().try_into().ok()?,references:self.reference_count().try_into().ok()?,instances:self.instance_count().try_into().ok()?,
    })}
    fn validate_references_cached(&self,cache:&mut ReferenceValidationCache)->io::Result<()>;
    fn string(&self,id:u32)->Option<&[u8]> {self.strings().get(id as usize).map(|string|string.data.as_slice())}
    fn reserve_proc_sentinel(&mut self)->io::Result<()> {
        if self.proc_count()==0xffff {self.append_proc(Proc {strings:[0xffff;4],source_parameter:255,source_kind:0,flags:4,extended_flags:None,code_locals_args:[0xffff;3]})?;}Ok(())
    }
    fn promote_object_ids(&mut self) {
        if [self.class_count(),self.mob_count(),self.string_count(),self.list_count(),self.proc_count(),self.variable_count(),
            self.reference_count(),self.instance_count(),self.map_object_count(),self.resource_count()].into_iter().any(|count|count>u16::MAX as usize) {
            self.header_mut().flags|=0x4000_0000;
        }
    }
    fn class_variable_declarations(&self,index:usize)->io::Result<Option<Vec<(u32,u32)>>> {
        if index>=self.class_count() {return Ok(None);}let class=self.class(index)?;let id=class.defining_variable_list_id();if id==0xffff {return Ok(None);}
        let words=self.list_words(id)?;if words.len()%2!=0 {return Err(io::Error::new(io::ErrorKind::InvalidData,"malformed class declaration list"));}
        Ok(Some(words.chunks_exact(2).map(|pair|(pair[0],pair[1])).collect()))
    }
    fn class_initial_values(&self,index:usize)->io::Result<Option<Vec<ClassInitialValue>>> {
        if index>=self.class_count() {return Ok(None);}let class=self.class(index)?;let id=class.initialized_variable_list_id();if id==0xffff {return Ok(None);}
        let words=self.list_words(id)?;let mut values=Vec::new();let mut at=0;
        while at<words.len() {let (value,len)=byond_dmb::operands::Value::decode(&words[at+1..]).map_err(|error|io::Error::new(io::ErrorKind::InvalidData,format!("malformed tagged value: {error:?}")))?;
            values.push(ClassInitialValue {variable_id:words[at],value});at+=len+1;}
        Ok(Some(values))
    }
    fn class_builtin_overrides(&self,index:usize)->io::Result<Option<Vec<ClassBuiltinOverride>>> {
        if index>=self.class_count() {return Ok(None);}let class=self.class(index)?;let id=class.overriding_variable_list_id();if id==0xffff {return Ok(None);}
        let words=self.list_words(id)?;let mut values=Vec::new();let mut at=0;
        while at<words.len() {let (value,len)=byond_dmb::operands::Value::decode(&words[at+1..]).map_err(|error|io::Error::new(io::ErrorKind::InvalidData,format!("malformed tagged value: {error:?}")))?;
            values.push(ClassBuiltinOverride {name_string_id:words[at],value});at+=len+1;}
        Ok(Some(values))
    }
}
pub(crate) fn attach_owner_proc(image:&mut impl AssemblyImage,owner:Option<u32>,owner_path:&str,verb:bool,proc_index:u32)->io::Result<Option<crate::wire_image::OwnerAttachment>> {
 use crate::wire_image::{OwnerTarget,OwnerAttachment};
 let target=if let Some(class)=owner {OwnerTarget::Class {class,slot:if verb {0}else {1}}}else if owner_path=="/world" {OwnerTarget::World}else {return Ok(None);};
 let before=match target {OwnerTarget::Class {class,slot}=>image.class(class as usize)?.lists_and_procs[slot as usize],OwnerTarget::World=>image.world().ids[3],OwnerTarget::VariableFooter=>*image.variable_footer()};
 let prepend=matches!(target,OwnerTarget::World);
 let before_len=if before==0xffff {0}else {image.list_len(before)?};
 let before_identity=if before==0xffff{None}else{image.owner_entry_identity(before)?};
 let after=if before==0xffff {let list=image.append_list(vec![proc_index].into())?;match target {OwnerTarget::Class {class,slot}=>image.class_mut(class as usize)?.lists_and_procs[slot as usize]=list,OwnerTarget::World=>image.world_mut().ids[3]=list,OwnerTarget::VariableFooter=>*image.variable_footer_mut()=list};list}else {image.extend_list_words(before,&[proc_index],prepend)?;before};
 Ok(Some(OwnerAttachment {target,before,after,before_len,proc_index,prepend,variable_flags:None,before_identity,tagged_value:None}))
}
fn attach_initial_value(image:&mut impl AssemblyImage,class:u32,variable:u32,words:Vec<u32>)->io::Result<crate::wire_image::OwnerAttachment>{
 use crate::wire_image::{OwnerAttachment,OwnerTarget};
 let (_,length)=byond_dmb::operands::Value::decode(&words).map_err(|error|io::Error::other(format!("{error:?}")))?;
 if length!=words.len()||words.len()>3||variable as usize>=image.variable_count(){return Err(io::Error::new(io::ErrorKind::InvalidData,"initial value operand shape"));}
 let target=OwnerTarget::Class{class,slot:3};let before=image.class(class as usize)?.lists_and_procs[3];
 let before_len=if before==0xffff{0}else{image.list_len(before)?};
 if before_len.checked_add(1+words.len()).is_none_or(|count|count>u16::MAX as usize){return Err(io::Error::new(io::ErrorKind::InvalidData,"initial value list bound"));}
 let before_identity=if before==0xffff{None}else{image.owner_entry_identity(before)?};
 let mut added=vec![variable];added.extend_from_slice(&words);
 let after=if before==0xffff{let id=image.append_list(added.into())?;image.class_mut(class as usize)?.lists_and_procs[3]=id;id}else{image.extend_list_words(before,&added,false)?;before};
 Ok(OwnerAttachment{target,before,after,before_len,proc_index:variable,prepend:false,variable_flags:None,before_identity,tagged_value:Some(words)})
}
fn attach_footer_variable(image:&mut impl AssemblyImage,variable:u32,flags:u32)->io::Result<crate::wire_image::OwnerAttachment> {attach_owner_variable(image,None,variable,flags)}
fn attach_owner_variable(image:&mut impl AssemblyImage,class:Option<u32>,variable:u32,flags:u32)->io::Result<crate::wire_image::OwnerAttachment> {
    let target=class.map_or(crate::wire_image::OwnerTarget::VariableFooter,|class|crate::wire_image::OwnerTarget::Class {class,slot:4});
    if variable as usize>=image.variable_count(){return Err(io::Error::new(io::ErrorKind::InvalidData,"footer variable ID out of range"));}
    let before=if let Some(class)=class {image.class(class as usize)?.lists_and_procs[4]}else{*image.variable_footer()};let before_len=if before==0xffff {0}else{image.list_len(before)?};
    if before_len%2!=0||before_len.checked_add(2).is_none_or(|len|len>u16::MAX as usize){return Err(io::Error::new(io::ErrorKind::InvalidData,"footer variable pair shape exceeds bound"));}
    let before_identity=if before==0xffff{None}else{image.owner_entry_identity(before)?};
    let after=if before==0xffff {let id=image.append_list(vec![variable,flags].into())?;if let Some(class)=class {image.class_mut(class as usize)?.lists_and_procs[4]=id;}else{*image.variable_footer_mut()=id;}id}else{image.extend_list_words(before,&[variable,flags],false)?;before};
    Ok(crate::wire_image::OwnerAttachment {target,before,after,before_len,proc_index:variable,prepend:false,variable_flags:Some(flags),before_identity,tagged_value:None})
}
impl AssemblyImage for Dmb {
    fn class_count(&self)->usize {self.classes.len()}
    fn class(&self,index:usize)->io::Result<Class> {self.classes.get(index).cloned().ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"class row missing"))}
    fn class_mut(&mut self,index:usize)->io::Result<&mut Class> {self.classes.get_mut(index).ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"class row missing"))}
    fn append_class(&mut self,row:Class)->io::Result<u32> {let id=u32::try_from(self.classes.len()).map_err(io::Error::other)?;self.classes.push(row);self.promote_object_ids();Ok(id)}
    fn replace_class(&mut self,index:usize,row:Class)->io::Result<()> {*self.class_mut(index)?=row;Ok(())}

    sections!(native);
    fn grid(&self)->io::Result<&Vec<GridRun>>{Ok(&self.grid)}
    fn grid_mut(&mut self)->io::Result<&mut Vec<GridRun>>{Ok(&mut self.grid)}
    fn grid_count(&self)->usize{self.grid.len()}
    fn grid_rows(&self,start:usize,end:usize)->io::Result<Vec<GridRun>>{if start>end||end-start>1024{return Err(io::Error::other("grid range bound"));}self.grid.get(start..end).map(|rows|rows.to_vec()).ok_or_else(||io::Error::other("grid range missing"))}
    fn append_grid(&mut self,row:GridRun)->io::Result<()>{self.grid.push(row);self.promote_object_ids();Ok(())}
    fn set_grid(&mut self,index:usize,row:GridRun)->io::Result<()>{*self.grid.get_mut(index).ok_or_else(||io::Error::other("grid missing"))?=row;Ok(())}
    fn clear_grid(&mut self)->io::Result<()>{self.grid.clear();Ok(())}
    fn mobs(&self)->io::Result<&Vec<MobType>>{Ok(&self.mobs)}
    fn mobs_mut(&mut self)->io::Result<&mut Vec<MobType>>{Ok(&mut self.mobs)}
    fn mob_count(&self)->usize{self.mobs.len()}
    fn mob_rows(&self,start:usize,end:usize)->io::Result<Vec<MobType>>{if start>end||end-start>1024{return Err(io::Error::other("mob range bound"));}self.mobs.get(start..end).map(|rows|rows.to_vec()).ok_or_else(||io::Error::other("mob range missing"))}
    fn append_mob(&mut self,row:MobType)->io::Result<()>{self.mobs.push(row);self.promote_object_ids();Ok(())}
    fn set_mob(&mut self,index:usize,row:MobType)->io::Result<()>{*self.mobs.get_mut(index).ok_or_else(||io::Error::other("mob missing"))?=row;Ok(())}
    fn clear_mob(&mut self)->io::Result<()>{self.mobs.clear();Ok(())}
    fn map_objects(&self)->io::Result<&Vec<MapObject>>{Ok(&self.map_objects)}
    fn map_objects_mut(&mut self)->io::Result<&mut Vec<MapObject>>{Ok(&mut self.map_objects)}
    fn map_object_count(&self)->usize{self.map_objects.len()}
    fn map_object_rows(&self,start:usize,end:usize)->io::Result<Vec<MapObject>>{if start>end||end-start>1024{return Err(io::Error::other("map_object range bound"));}self.map_objects.get(start..end).map(|rows|rows.to_vec()).ok_or_else(||io::Error::other("map_object range missing"))}
    fn append_map_object(&mut self,row:MapObject)->io::Result<()>{self.map_objects.push(row);self.promote_object_ids();Ok(())}
    fn set_map_object(&mut self,index:usize,row:MapObject)->io::Result<()>{*self.map_objects.get_mut(index).ok_or_else(||io::Error::other("map_object missing"))?=row;Ok(())}
    fn clear_map_object(&mut self)->io::Result<()>{self.map_objects.clear();Ok(())}
    fn resources(&self)->io::Result<&Vec<ResourceRef>>{Ok(&self.resources)}
    fn resources_mut(&mut self)->io::Result<&mut Vec<ResourceRef>>{Ok(&mut self.resources)}
    fn resource_count(&self)->usize{self.resources.len()}
    fn resource_rows(&self,start:usize,end:usize)->io::Result<Vec<ResourceRef>>{if start>end||end-start>1024{return Err(io::Error::other("resource range bound"));}self.resources.get(start..end).map(|rows|rows.to_vec()).ok_or_else(||io::Error::other("resource range missing"))}
    fn append_resource(&mut self,row:ResourceRef)->io::Result<()>{self.resources.push(row);self.promote_object_ids();Ok(())}
    fn set_resource(&mut self,index:usize,row:ResourceRef)->io::Result<()>{*self.resources.get_mut(index).ok_or_else(||io::Error::other("resource missing"))?=row;Ok(())}
    fn clear_resource(&mut self)->io::Result<()>{self.resources.clear();Ok(())}
    fn replace_resources(&mut self,rows:Vec<ResourceRef>)->io::Result<()>{self.resources=rows;self.promote_object_ids();Ok(())}
    fn proc_references(&self)->io::Result<&Vec<u32>>{Ok(&self.proc_references)}
    fn proc_references_mut(&mut self)->io::Result<&mut Vec<u32>>{Ok(&mut self.proc_references)}
    fn instances(&self)->io::Result<&Vec<Instance>>{Ok(&self.instances)}
    fn instances_mut(&mut self)->io::Result<&mut Vec<Instance>>{Ok(&mut self.instances)}
    fn reference_count(&self)->usize{self.proc_references.len()}
    fn instance_count(&self)->usize{self.instances.len()}
    fn reference_rows(&self,start:usize,end:usize)->io::Result<Vec<u32>>{if start>end||end-start>1024{return Err(io::Error::other("reference range bound"));}self.proc_references.get(start..end).map(|rows|rows.to_vec()).ok_or_else(||io::Error::other("reference range missing"))}
    fn instance_rows(&self,start:usize,end:usize)->io::Result<Vec<Instance>>{if start>end||end-start>1024{return Err(io::Error::other("instance range bound"));}self.instances.get(start..end).map(|rows|rows.to_vec()).ok_or_else(||io::Error::other("instance range missing"))}
    fn append_reference(&mut self,row:u32)->io::Result<()>{self.proc_references.push(row);self.promote_object_ids();Ok(())}
    fn set_reference(&mut self,index:usize,row:u32)->io::Result<()>{*self.proc_references.get_mut(index).ok_or_else(||io::Error::other("reference missing"))?=row;Ok(())}
    fn append_instance(&mut self,row:Instance)->io::Result<()>{self.instances.push(row);self.promote_object_ids();Ok(())}
    fn set_instance(&mut self,index:usize,row:Instance)->io::Result<()>{*self.instances.get_mut(index).ok_or_else(||io::Error::other("instance missing"))?=row;Ok(())}

    fn strings(&self)->&Vec<DmString>{&self.strings}
    fn strings_mut(&mut self)->&mut Vec<DmString>{&mut self.strings}

    fn proc_count(&self)->usize {self.procs.len()}
    fn proc(&self,index:usize)->io::Result<Proc> {self.procs.get(index).cloned().ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"procedure row missing"))}
    fn append_proc(&mut self,row:Proc)->io::Result<u32> {let index=u32::try_from(self.procs.len()).map_err(io::Error::other)?;self.procs.push(row);self.promote_object_ids();Ok(index)}
    fn replace_proc(&mut self,index:usize,row:Proc)->io::Result<()> {*self.procs.get_mut(index).ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"procedure row missing"))?=row;Ok(())}
    fn variable_count(&self)->usize {self.variables.len()}
    fn variable(&self,index:usize)->io::Result<Variable> {self.variables.get(index).cloned().ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"variable row missing"))}
    fn append_variable(&mut self,row:Variable)->io::Result<u32> {let index=u32::try_from(self.variables.len()).map_err(io::Error::other)?;self.variables.push(row);self.promote_object_ids();Ok(index)}
    fn replace_variable(&mut self,index:usize,row:Variable)->io::Result<()> {*self.variables.get_mut(index).ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"variable row missing"))?=row;Ok(())}

    fn list_count(&self)->usize {self.lists.len()}
    fn list_words(&self,id:u32)->io::Result<ListWords> {self.lists.get(id as usize).cloned().ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"list ID out of range"))}
    fn resident_list(&self,id:u32)->Option<&ListWords> {self.lists.get(id as usize)}
    fn list_mut(&mut self,id:u32)->io::Result<&mut ListWords> {self.lists.get_mut(id as usize).ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"list ID out of range"))}
    fn append_list(&mut self,words:ListWords)->io::Result<u32> {if self.lists.len()==0xffff {self.lists.push(Vec::new());}
        let id=u32::try_from(self.lists.len()).map_err(io::Error::other)?;self.lists.push(words);self.promote_object_ids();Ok(id)}
    fn validate_references_cached(&self,cache:&mut ReferenceValidationCache)->io::Result<()> {self.validate_references_incremental(cache)}
}
impl AssemblyImage for crate::wire_image::WireImageBuilder {
    fn append_initial_value(&mut self,class:u32,variable:u32,words:Vec<u32>)->io::Result<()> {let event=attach_initial_value(self,class,variable,words)?;self.record_owner_attachment(event);Ok(())}
    fn attach_variable_to_owner(&mut self,class:u32,variable:u32,flags:u32)->io::Result<()> {let event=attach_owner_variable(self,Some(class),variable,flags)?;self.record_owner_attachment(event);Ok(())}
    fn attach_variable_to_footer(&mut self,variable:u32,flags:u32)->io::Result<()> {let event=attach_footer_variable(self,variable,flags)?;self.record_owner_attachment(event);Ok(())}

    fn wire_builder(&self)->Option<&crate::wire_image::WireImageBuilder> {Some(self)}
    fn wire_builder_mut(&mut self)->Option<&mut crate::wire_image::WireImageBuilder> {Some(self)}
    fn physical_range_cursor(&self)->Option<crate::wire_image::PhysicalRangeCursor> {Some(self.range_cursor())}
    fn capture_physical_range(&mut self,start:crate::wire_image::PhysicalRangeCursor)->io::Result<Option<crate::wire_image::RangeCaptureToken>> {self.capture_range(start).map(Some)}
    fn export_physical_range(&mut self,start:crate::wire_image::PhysicalRangeCursor)->io::Result<Option<crate::wire_image::PhysicalRange>> {self.export_range(start).map(Some)}
    fn append_physical_range(&mut self,range:&crate::wire_image::PhysicalRange)->io::Result<bool> {self.append_range(range).map(|()|true)}

    fn proc_row_identity(&self,index:usize)->io::Result<Option<String>> {let end=index.checked_add(1).ok_or_else(||io::Error::new(io::ErrorKind::InvalidInput,"proc identity overflow"))?;WireRecordSource::proc_range_identity(self,index,end)}
    fn variable_row_identity(&self,index:usize)->io::Result<Option<String>> {let end=index.checked_add(1).ok_or_else(||io::Error::new(io::ErrorKind::InvalidInput,"variable identity overflow"))?;WireRecordSource::variable_range_identity(self,index,end)}
    fn owner_entry_identity(&self,id:u32)->io::Result<Option<ListReferenceIdentity>> {self.addressed_owner_entry_identity(id)}
    fn list_rows_share_source(&self,left:u32,right:u32)->io::Result<Option<bool>>{self.lists.rows_share_source(left as usize,right as usize)}
    fn list_reference_identity(&self,id:u32)->io::Result<Option<ListReferenceIdentity>> {let width=if self.header().flags&0x4000_0000!=0 {4}else{2};WireListSource::reference_identity(&self.lists,id as usize,width)}

    fn class_count(&self)->usize {self.classes.len()}
    fn class(&self,index:usize)->io::Result<Class> {self.classes.get(index)}
    fn class_mut(&mut self,index:usize)->io::Result<&mut Class> {self.classes.row_mut(index)}
    fn append_class(&mut self,row:Class)->io::Result<u32> {let id=self.classes.append(row)?;self.promote_object_ids();Ok(id)}
    fn replace_class(&mut self,index:usize,row:Class)->io::Result<()> {self.classes.replace(index,row)}
    fn class_range(&self,start:usize,end:usize)->io::Result<Vec<Class>> {self.classes.range(start,end)}

    fn attach_proc_to_owner(&mut self,owner:Option<u32>,owner_path:&str,verb:bool,proc_index:u32)->io::Result<()> {if let Some(event)=attach_owner_proc(self,owner,owner_path,verb,proc_index)? {self.record_owner_attachment(event);}Ok(())}

    sections!(physical);
    fn grid(&self)->io::Result<&Vec<GridRun>>{self.grid.resident_rows()}
    fn grid_mut(&mut self)->io::Result<&mut Vec<GridRun>>{let rows=self.grid.materialize_mut()?;self.scalar_references.revoke(ScalarReferenceRole::Grid);Ok(rows)}
    fn grid_count(&self)->usize{self.grid.len()}
    fn grid_rows(&self,start:usize,end:usize)->io::Result<Vec<GridRun>>{self.grid.rows(start,end)}
    fn append_grid(&mut self,row:GridRun)->io::Result<()>{let start=self.grid.len();self.grid.append(row)?;self.record_scalar_append(ScalarReferenceRole::Grid,start);self.promote_object_ids();Ok(())}
    fn set_grid(&mut self,index:usize,row:GridRun)->io::Result<()>{self.grid.set(index,row)?;self.scalar_references.mutate(ScalarReferenceRole::Grid,index);Ok(())}
    fn clear_grid(&mut self)->io::Result<()>{self.grid.clear();self.scalar_references.revoke(ScalarReferenceRole::Grid);Ok(())}
    fn mobs(&self)->io::Result<&Vec<MobType>>{self.mobs.resident_rows()}
    fn mobs_mut(&mut self)->io::Result<&mut Vec<MobType>>{let rows=self.mobs.materialize_mut()?;self.scalar_references.revoke(ScalarReferenceRole::Mob);Ok(rows)}
    fn mob_count(&self)->usize{self.mobs.len()}
    fn class_inherits_source(&self,class:u32,path:&[u8])->io::Result<Option<bool>>{self.indexed_class_inherits(class,path)}
    fn first_mob_record(&self,class:u32)->io::Result<Option<usize>>{match self.indexed_mob_record(class)?{Some(value)=>Ok(value),None=>linear_mob_record(self,class)}}
    fn mob_rows(&self,start:usize,end:usize)->io::Result<Vec<MobType>>{self.mobs.rows(start,end)}
    fn append_mob(&mut self,row:MobType)->io::Result<()>{let start=self.mobs.len();self.mobs.append(row)?;self.record_scalar_append(ScalarReferenceRole::Mob,start);self.promote_object_ids();Ok(())}
    fn set_mob(&mut self,index:usize,row:MobType)->io::Result<()>{self.mobs.set(index,row)?;self.scalar_references.mutate(ScalarReferenceRole::Mob,index);Ok(())}
    fn clear_mob(&mut self)->io::Result<()>{self.mobs.clear();self.scalar_references.revoke(ScalarReferenceRole::Mob);Ok(())}
    fn map_objects(&self)->io::Result<&Vec<MapObject>>{self.map_objects.resident_rows()}
    fn map_objects_mut(&mut self)->io::Result<&mut Vec<MapObject>>{let rows=self.map_objects.materialize_mut()?;self.scalar_references.revoke(ScalarReferenceRole::MapObject);Ok(rows)}
    fn map_object_count(&self)->usize{self.map_objects.len()}
    fn map_object_rows(&self,start:usize,end:usize)->io::Result<Vec<MapObject>>{self.map_objects.rows(start,end)}
    fn append_map_object(&mut self,row:MapObject)->io::Result<()>{let start=self.map_objects.len();self.map_objects.append(row)?;self.record_scalar_append(ScalarReferenceRole::MapObject,start);self.promote_object_ids();Ok(())}
    fn set_map_object(&mut self,index:usize,row:MapObject)->io::Result<()>{self.map_objects.set(index,row)?;self.scalar_references.mutate(ScalarReferenceRole::MapObject,index);Ok(())}
    fn clear_map_object(&mut self)->io::Result<()>{self.map_objects.clear();self.scalar_references.revoke(ScalarReferenceRole::MapObject);Ok(())}
    fn resources(&self)->io::Result<&Vec<ResourceRef>>{self.resources.resident_rows()}
    fn resources_mut(&mut self)->io::Result<&mut Vec<ResourceRef>>{let rows=self.resources.materialize_mut()?;Ok(rows)}
    fn resource_count(&self)->usize{self.resources.len()}
    fn resource_rows(&self,start:usize,end:usize)->io::Result<Vec<ResourceRef>>{self.resources.rows(start,end)}
    fn append_resource(&mut self,row:ResourceRef)->io::Result<()>{self.resources.append(row)?;self.promote_object_ids();Ok(())}
    fn set_resource(&mut self,index:usize,row:ResourceRef)->io::Result<()>{self.resources.set(index,row)?;Ok(())}
    fn clear_resource(&mut self)->io::Result<()>{self.resources.clear();Ok(())}
    fn replace_resources(&mut self,rows:Vec<ResourceRef>)->io::Result<()>{self.resources=crate::scalar_snapshot::Column::resident(rows);self.promote_object_ids();Ok(())}
    fn proc_references(&self)->io::Result<&Vec<u32>>{self.references.resident_rows()}
    fn proc_references_mut(&mut self)->io::Result<&mut Vec<u32>>{let rows=self.references.materialize_mut()?;self.scalar_references.revoke(ScalarReferenceRole::ProcedureReference);Ok(rows)}
    fn instances(&self)->io::Result<&Vec<Instance>>{self.instances.resident_rows()}
    fn instances_mut(&mut self)->io::Result<&mut Vec<Instance>>{let rows=self.instances.materialize_mut()?;self.scalar_references.revoke(ScalarReferenceRole::Instance);Ok(rows)}
    fn reference_count(&self)->usize{self.references.len()}
    fn instance_count(&self)->usize{self.instances.len()}
    fn reference_rows(&self,start:usize,end:usize)->io::Result<Vec<u32>>{self.references.rows(start,end)}
    fn instance_rows(&self,start:usize,end:usize)->io::Result<Vec<Instance>>{self.instances.rows(start,end)}
    fn append_reference(&mut self,row:u32)->io::Result<()>{self.append_scalar_reference(row)}
    fn set_reference(&mut self,index:usize,row:u32)->io::Result<()>{self.references.set(index,row)?;self.scalar_references.mutate(ScalarReferenceRole::ProcedureReference,index);Ok(())}
    fn append_instance(&mut self,row:Instance)->io::Result<()>{self.append_scalar_instance(row)}
    fn set_instance(&mut self,index:usize,row:Instance)->io::Result<()>{self.instances.set(index,row)?;self.scalar_references.mutate(ScalarReferenceRole::Instance,index);Ok(())}

    fn string_lookup_view(&self)->io::Result<crate::string_lookup::LookupView>{self.strings.lookup_view()}
    fn string_count(&self)->usize{self.strings.len()}
    fn string_value(&self,id:u32)->io::Result<Option<crate::string_snapshot::StringValue>>{self.strings.value(id)}
    fn string_row(&self,index:usize)->io::Result<DmString>{self.strings.row(index).map(|row|row.row().clone())}
    fn strings(&self)->&Vec<DmString>{self.strings.resident_rows()}
    fn strings_mut(&mut self)->&mut Vec<DmString>{self.string_prefix.revoke();self.strings.materialize_mut().expect("explicit eager string compatibility failed")}
    fn append_string(&mut self,row:DmString){self.strings.push(row);}
    fn class_row_license(&self,index:usize)->Option<crate::typed_table::RowLicense>{self.classes.row_license(index)}
    fn binding_changes_checkpoint(&self)->Option<(crate::typed_table::RowChangeCheckpoint,crate::typed_table::RowChangeCheckpoint)>{Some((self.classes.changes_checkpoint(),self.lists.changes_checkpoint()))}
    fn binding_changes_since(&self,checkpoint:&(crate::typed_table::RowChangeCheckpoint,crate::typed_table::RowChangeCheckpoint))->Option<(Vec<std::ops::Range<usize>>,Vec<std::ops::Range<usize>>)>{Some((self.classes.changes_since(&checkpoint.0)?,self.lists.changes_since(&checkpoint.1)?))}
    fn list_row_license(&self,index:usize)->Option<crate::typed_table::RowLicense>{self.lists.row_license(index)}
    fn accepts_list_row(&self,license:&crate::typed_table::RowLicense)->bool{self.lists.accepts_row(license)}
    fn accepts_class_row(&self,license:&crate::typed_table::RowLicense)->bool{self.classes.accepts_row(license)}
    fn variable_row_license(&self,index:usize)->Option<crate::typed_table::RowLicense>{self.variables.row_license(index)}
    fn accepts_variable_row(&self,license:&crate::typed_table::RowLicense)->bool{self.variables.accepts_row(license)}
    fn proc_row_license(&self,index:usize)->Option<crate::typed_table::RowLicense>{self.procs.row_license(index)}
    fn accepts_proc_row(&self,license:&crate::typed_table::RowLicense)->bool{self.procs.accepts_row(license)}
    fn string_prefix_license(&self)->Option<crate::typed_table::PrefixLicense>{Some(self.string_prefix.license(self.strings.len()))}
    fn accepts_string_prefix(&self,license:&crate::typed_table::PrefixLicense)->bool{self.string_prefix.accepts(license,self.strings.len())}
    fn binding_prefix_license(&self)->Option<BindingPrefixLicense>{Some(BindingPrefixLicense{variables:self.variables.prefix_license(),procs:self.procs.prefix_license(),strings:self.string_prefix.license(self.strings.len())})}
    fn accepts_binding_prefix(&self,license:&BindingPrefixLicense)->bool{self.variables.accepts_prefix(&license.variables)&&self.procs.accepts_prefix(&license.procs)&&self.string_prefix.accepts(&license.strings,self.strings.len())}

    fn supports_typed_segments(&self)->bool {true}
    fn append_proc_source_segments(&mut self,rows:Vec<crate::typed_table::TableSegment<Proc>>)->io::Result<std::ops::Range<usize>> {self.append_proc_segments(rows)}
    fn append_variable_source_segments(&mut self,rows:Vec<crate::typed_table::TableSegment<Variable>>)->io::Result<std::ops::Range<usize>> {self.append_variable_segments(rows)}

    fn proc_count(&self)->usize {self.procs.len()}
    fn proc(&self,index:usize)->io::Result<Proc> {self.procs.get(index)}
    fn append_proc(&mut self,row:Proc)->io::Result<u32> {let index=self.procs.append(row)?;self.promote_object_ids();Ok(index)}
    fn replace_proc(&mut self,index:usize,row:Proc)->io::Result<()> {self.procs.replace(index,row)}
    fn visit_procedure_path_strings(&self,consume:&mut dyn FnMut(usize,u32)->io::Result<()>)->io::Result<()>{self.procs.visit_projection(crate::typed_projection::PROCEDURE_NAMES,&mut |at,value|consume(at,value[0]))}
    fn named_procedure_ids(&self)->io::Result<dm_store::AddressedMap<u32>>{crate::wire_image::WireImageBuilder::named_procedure_ids(self)}
    fn visit_procedure_constant_variables(&self,consume:&mut dyn FnMut(usize,u32)->io::Result<()>)->io::Result<()>{self.variables.visit_projection(crate::typed_projection::PROCEDURE_VALUES,&mut |at,value|consume(at,value[0]))}
    fn visit_class_value_lists(&self,consume:&mut dyn FnMut(u32)->io::Result<()>)->io::Result<()>{self.classes.visit_projection(crate::typed_projection::CLASS_VALUE_LISTS,&mut |_,values|{for id in values{if id!=0xffff{consume(id)?;}}Ok(())})}
    fn variable_count(&self)->usize {self.variables.len()}
    fn variable(&self,index:usize)->io::Result<Variable> {self.variables.get(index)}
    fn append_variable(&mut self,row:Variable)->io::Result<u32> {let index=self.variables.append(row)?;self.promote_object_ids();Ok(index)}
    fn replace_variable(&mut self,index:usize,row:Variable)->io::Result<()> {self.variables.replace(index,row)}

    fn list_count(&self)->usize {self.lists.len()}
    fn list_words(&self,id:u32)->io::Result<ListWords> {self.lists.read_words(id as usize)}
    fn list_projection(&self,id:u32,schema:crate::list_projection::Schema)->io::Result<Vec<[u32;2]>> {self.lists.project(id as usize,schema)}
    fn observe_variable_pair_projection(&self,id:u32)->io::Result<()>{let width=if self.metadata.header.flags&0x4000_0000!=0{4}else{2};self.lists.observe_variable_pair_projection(id as usize,width)}
    fn variable_pair_append_parts(&self,id:u32)->io::Result<Option<crate::wire_image::VariablePairAppendParts>>{let width=if self.metadata.header.flags&0x4000_0000!=0{4}else{2};self.lists.variable_pair_append_parts(id as usize,width)}
    fn list_len(&self,id:u32)->io::Result<usize> {WireListSource::word_count(&self.lists,id as usize)}
    fn resident_list(&self,id:u32)->Option<&ListWords> {self.lists.resident_words(id as usize)}
    fn list_mut(&mut self,id:u32)->io::Result<&mut ListWords> {self.lists.materialize_mut(id as usize)}
    fn extend_list_words(&mut self,id:u32,added:&[u32],prepend:bool)->io::Result<()> {let width=if self.metadata.header.flags&0x4000_0000!=0{4}else{2};self.lists.extend_words(id as usize,added,prepend,width)}
    fn replace_list_words(&mut self,id:u32,words:ListWords)->io::Result<()> {self.lists.replace_resident(id as usize,words)}
    fn relocate_list_words(&mut self,id:u32,sites:Vec<crate::wire_relocation::RelocationSite>)->io::Result<()> {
        let width=if self.metadata.header.flags&0x4000_0000!=0{4}else{2};
        self.lists.relocate(id as usize,width,sites)
    }
    fn append_list_copy(&mut self,id:u32)->io::Result<u32>{
        // Validate before reserving the sentinel so invalid copies do not mutate.
        if id as usize>=self.lists.len(){return Err(io::Error::new(io::ErrorKind::InvalidInput,"list copy source out of bounds"));}
        if self.lists.len()==0xffff{self.lists.append_resident(Vec::new());}
        let width=if self.metadata.header.flags&0x4000_0000!=0{4}else{2};
        let copied=u32::try_from(self.lists.append_copy(id as usize,width)?).map_err(io::Error::other)?;self.promote_object_ids();Ok(copied)
    }
    fn append_list(&mut self,words:ListWords)->io::Result<u32> {if self.lists.len()==0xffff {self.lists.append_resident(Vec::new());}
        let id=u32::try_from(self.lists.append_resident(words)).map_err(io::Error::other)?;self.promote_object_ids();Ok(id)}
    fn validate_references_cached(&self,cache:&mut ReferenceValidationCache)->io::Result<()> {self.metadata.validate_physical_sources(&self.lists,self,cache)}
    fn append_code_handle(&mut self,handle:crate::wire_image::VerifiedCodeHandle)->io::Result<u32> {self.append_verified_code(handle)}
    fn relink_code_handle(&self,handle:&crate::wire_image::VerifiedCodeHandle,plan:&crate::wire_relocation::RelocationPlan)->io::Result<crate::wire_image::VerifiedCodeHandle> {self.relink_code(handle,plan)}
}

fn linear_mob_record<I:AssemblyImage+?Sized>(image:&I,class:u32)->io::Result<Option<usize>>{
 for start in (0..image.mob_count()).step_by(1024){let end=(start+1024).min(image.mob_count());let rows=image.mob_rows(start,end)?;
  if rows.len()!=end-start{return Err(io::Error::new(io::ErrorKind::InvalidData,"incomplete mob descriptor window"));}
  if let Some(offset)=rows.iter().position(|row|row.class==class){return Ok(Some(start+offset));}
 }Ok(None)
}
