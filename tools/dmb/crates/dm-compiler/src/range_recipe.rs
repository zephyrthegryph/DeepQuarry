//! Portable range inputs derived from the ordinary object witness producer.
//! This keeps physical relocation independent of the project's dense layout.
use super::*;
use serde::{Deserialize,Serialize};
const MAX_BYTES:usize=16*1024*1024;
const MAX_SITES:usize=262144;
// One finish request borrows immutable producer maps. No dense-ID answer
// survives this request or relies on a hash/path identity as authority.
struct ReverseNames<'a>{source:&'a HashMap<String,u32>,index:Option<HashMap<u32,&'a str>>,attempted:bool,account:Arc<dm_work::retained_memory::AllocationAccount>,lease:Option<dm_work::retained_memory::AllocationReservation>}
impl<'a> ReverseNames<'a>{
 fn new(source:&'a HashMap<String,u32>,account:Arc<dm_work::retained_memory::AllocationAccount>)->Self{Self{source,index:None,attempted:false,account,lease:None}}
 fn get(&mut self,id:u32)->Option<&'a str>{
  if !self.attempted{
   self.attempted=true;
   // 128 bytes per input covers hash-table spare capacity/control bytes for
   // fixed (u32,&str) entries. Names remain borrowed, including aliases.
   let allowance=self.source.len().checked_mul(128).and_then(|bytes|bytes.checked_add(512));
   if let Some(lease)=allowance.and_then(|bytes|self.account.try_reserve(bytes,MAX_BYTES)){
    let mut index=HashMap::<u32,&str>::with_capacity(self.source.len());
    for(name,value)in self.source{index.entry(*value).and_modify(|old|{if name.as_str()<*old{*old=name.as_str();}}).or_insert(name.as_str());}
    self.index=Some(index);self.lease=Some(lease);
   }
  }
  if let Some(index)=&self.index{return index.get(&id).copied();}
  self.source.iter().filter(|(_,value)|**value==id).map(|(name,_)|name.as_str()).min()
 }
}

/// Catalog authority is the immutable producer borrow, never a persisted ID map.
pub(super) struct ReverseGlobals<'a>{source:&'a Globals,index:Option<HashMap<u32,String>>,attempted:bool,account:Arc<dm_work::retained_memory::AllocationAccount>,leases:Vec<dm_work::retained_memory::AllocationReservation>}
impl<'a> ReverseGlobals<'a>{
 pub(super) fn new(source:&'a Globals)->Self{Self{source,index:None,attempted:false,account:Default::default(),leases:Vec::new()}}
 fn prepare(&mut self)->Result<(),String>{
  if self.attempted{return Ok(());}self.attempted=true;
  let Some(backing)=self.source.len().checked_mul(256).and_then(|bytes|bytes.checked_add(512)).and_then(|bytes|self.account.try_reserve(bytes,MAX_BYTES)) else{return Ok(());};
  let mut names=HashMap::<u32,String>::with_capacity(self.source.len());
  let mut leases=Vec::with_capacity(self.source.len());let mut admitted=true;
  self.source.visit(&mut|key,id|{
   if admitted&&names.get(id).is_none_or(|old|key<old.as_str()){
    // Reserve before copying every selected name; retained replacement leases
    // conservatively cover superseded aliases until this traversal completes.
    if let Some(lease)=self.account.try_reserve(key.len().saturating_add(64),MAX_BYTES){names.insert(*id,key.to_owned());leases.push(lease);}else{admitted=false;}
   }Ok(())
  })?;
  if admitted{leases.push(backing);self.index=Some(names);self.leases=leases;}
  Ok(())
 }
}

#[derive(Clone,Serialize,Deserialize)]
pub(super) struct StringRead {pub old:u32,#[serde(deserialize_with="bounded_string_bytes")] pub bytes:Arc<[u8]>}
#[derive(Clone,Serialize,Deserialize)]
pub(super) struct CodeRead {
    pub list:u32,pub offset:u32,pub tag:Option<u8>,pub expected:u32,
    pub invocation:u32,pub symbol:Option<Symbol>,
}
#[derive(Default)]
pub(super) struct Capture {pub strings:Vec<StringRead>,pub code:Vec<CodeRead>,bytes:usize,pub procedures:usize,pub failed:bool}
impl Capture {
    /// Exact current operands come from replay's assignment witness or a newly
    /// linked object's witness, never from an integer scan of bytecode.
    pub fn observe<I:AssemblyImage>(&mut self,invocation:usize,fragment:&procedure_fragments::OutputFragment,
        proc_index:usize,image:&I,current_symbols:&[Option<u32>],string_ids:&[(u32,u32)],debug_ids:&[(u32,u32)]) {
        if self.failed{return;}
        if !fragment.helpers.is_empty()||current_symbols.len()!=fragment.relocations.len()||debug_ids.len()!=fragment.debug.len(){self.failed=true;return;}
        let Ok(record)=image.proc(proc_index) else{self.failed=true;return;};
        let Some(invocation)=u32::try_from(invocation).ok() else{self.failed=true;return;};
        let map_string=|old:u32|if old==0xffff{Some(old)}else{string_ids.iter().find(|(saved,_)|*saved==old).map(|(_,current)|*current)};
        for recipe in &fragment.strings {
            let id=match recipe {
                procedure_fragments::StringRecipe::Bytes{old_id,..}=>map_string(*old_id),
                procedure_fragments::StringRecipe::Debug{index}=>debug_ids.get(*index).map(|(file,_)|*file),
            };
            let Some(id)=id else{self.failed=true;return;};
            if crate::native_reserved_string_id(id){continue;}
            let Ok(Some(bytes))=image.string_value(id) else{self.failed=true;return;};
            self.bytes=self.bytes.saturating_add(bytes.len()+64);
            if self.bytes>MAX_BYTES||self.strings.len()>=65536{self.failed=true;return;}
            self.strings.push(StringRead{old:id,bytes:Arc::from(bytes.as_ref())});
        }
        for (slot,relocation) in fragment.relocations.iter().enumerate() {
            let expected=if relocation.symbol.table==Table::String {
                fragment.linked.as_ref().and_then(|linked|linked.symbol_ids.get(slot)).and_then(|old|map_string(*old))
            }else{current_symbols[slot]};
            let Some(expected)=expected else{self.failed=true;return;};
            self.bytes=self.bytes.saturating_add(relocation.symbol.key.len()+128);
            if self.bytes>MAX_BYTES||self.code.len()>=MAX_SITES{self.failed=true;return;}
            self.code.push(CodeRead{list:record.code_locals_args[0],offset:relocation.offset,tag:relocation.packed_tag,expected,invocation,
                symbol:(relocation.symbol.table!=Table::String).then(||relocation.symbol.clone())});
        }
        for (mark,(file,_)) in fragment.debug.iter().zip(debug_ids) {
            self.bytes=self.bytes.saturating_add(96);
            if self.bytes>MAX_BYTES||self.code.len()>=MAX_SITES{self.failed=true;return;}
            self.code.push(CodeRead{list:record.code_locals_args[0],offset:mark.file_offset,tag:None,expected:*file,invocation,symbol:None});
        }
        self.procedures+=1;
    }
}
/// Actual authored output identities, extended only as procedures are emitted.
/// Dense IDs are never inferred from source order or historical table contents.
#[derive(Default)]
pub(super) struct PrefixProcedures {by_id:HashMap<u32,usize>,by_key:HashMap<crate::ProcKey,u32>,seen:usize,bytes:usize,failed:bool}
impl PrefixProcedures {
    pub fn observe(&mut self,emitted:&impl super::ordered_rows::OrderedRowSource<PhysicalEmittedProc>,keys:&[crate::ProcKey]) {
        if self.failed{return;}
        while self.seen<emitted.len(){
            let Some(key)=keys.get(self.seen) else{self.failed=true;return;};let Some(row)=emitted.get(self.seen)else{self.failed=true;return;};
            let Ok(id)=u32::try_from(row.proc_index) else{self.failed=true;return;};
            self.bytes=self.bytes.saturating_add(key.path.len()+128);
            if row.path!=key.path||self.bytes>MAX_BYTES||self.by_id.contains_key(&id)||self.by_key.contains_key(key){self.failed=true;return;}
            self.by_id.insert(id,self.seen);self.by_key.insert(key.clone(),id);self.seen+=1;
        }
    }
    pub fn key<'a>(&self,id:u32,keys:&'a[crate::ProcKey])->Option<&'a crate::ProcKey>{if self.failed{return None;}keys.get(*self.by_id.get(&id)?)}
    pub fn id(&self,key:&crate::ProcKey)->Option<u32>{if self.failed{return None;}self.by_key.get(key).copied()}
}
pub(super) struct StringPlan {pub assignments:HashMap<u32,u32>,pub additions:Vec<DmString>,pub by_bytes:HashMap<Arc<[u8]>,u32>,before:HashMap<u32,Option<u32>>,before_rows:Vec<(u32,Arc<[u8]>)>,entry_start:usize,lookup_identity:Option<[u8;32]>}
impl StringPlan {
    pub fn bind_lookup(&mut self,identity:[u8;32]){self.lookup_identity=Some(identity);}
    pub fn before_membership(&self,reads:&[StringRead],start:usize,identity:Option<[u8;32]>)->Result<Option<&HashMap<u32,Option<u32>>>,String>{
        if self.entry_start!=start{return Err("string plan allocation entry changed".into());}
        let Some(expected)=self.lookup_identity else{return Ok(None);};
        if identity!=Some(expected){return Err("string plan lookup producer changed".into());}
        if reads.len()!=self.before_rows.len()||!reads.iter().zip(&self.before_rows).all(|(read,(old,bytes))|read.old==*old&&(Arc::ptr_eq(&read.bytes,bytes)||read.bytes==*bytes)){return Err("string plan source inventory changed".into());}
        Ok(Some(&self.before))
    }
}
/// Simulate exactly the normal interner's first-ID and reserved-slot rules.
/// The live StringIndex and output image remain unchanged until all relocation
/// operands and owner mutations have passed physical preflight.
pub(super) fn plan_strings(reads:&[StringRead],index:&StringIndex,start:usize)->Result<StringPlan,String> {
    let mut plan=plan_strings_with_lookup(reads,start,|bytes|index.0.get(bytes))?;plan.bind_lookup(index.0.identity());Ok(plan)
}
/// The same interning program against a bounded virtual overlay. Callers may
/// supply earlier licensed additions without cloning the global string index.
pub(super) fn plan_strings_with_lookup(reads:&[StringRead],start:usize,mut lookup:impl FnMut(&[u8])->Result<Option<u32>,String>)->Result<StringPlan,String> {
    if reads.len()>65536{return Err("portable range string read budget".into());}
    let mut by_bytes=HashMap::<Arc<[u8]>,u32>::new();let mut assignments=HashMap::new();let mut additions=Vec::new();let mut before=HashMap::new();let mut before_rows=Vec::new();let mut bytes=0usize;let mut added_bytes=0usize;
    for read in reads {
        bytes=bytes.saturating_add(read.bytes.len()+160);
        if bytes>MAX_BYTES{return Err("portable range string byte budget".into());}
        let observed=lookup(read.bytes.as_ref())?;
        if before.insert(read.old,observed).is_some_and(|old|old!=observed){return Err("portable range conflicting before membership".into());}
        before_rows.push((read.old,Arc::clone(&read.bytes)));
        let current=if let Some(id)=observed{id}else if let Some(id)=by_bytes.get(&read.bytes){*id}else {
            loop {
                let id=u32::try_from(start.checked_add(additions.len()).ok_or("portable range string overflow")?).map_err(|_|"portable range string overflow")?;
                if crate::native_reserved_string_id(id){additions.push(DmString{data:(Vec::new()).into(),long_chunks:0});continue;}
                added_bytes=added_bytes.saturating_add(read.bytes.len());
                additions.push(DmString{long_chunks:u16::try_from(read.bytes.len()/u16::MAX as usize).unwrap_or(u16::MAX),data:read.bytes.to_vec().into()});
                break id;
            }
        };
        by_bytes.insert(Arc::clone(&read.bytes),current);
        if assignments.insert(read.old,current).is_some_and(|old|old!=current){return Err("portable range ambiguous old string ID".into());}
    }
    // Charge all retained map buckets/vector capacity and copied addition bytes,
    // including the shared source byte leases conservatively.
    let retained=bytes.saturating_add(added_bytes)
        .saturating_add(assignments.capacity().saturating_mul(32))
        .saturating_add(by_bytes.capacity().saturating_mul(48))
        .saturating_add(before.capacity().saturating_mul(32))
        .saturating_add(before_rows.capacity().saturating_mul(std::mem::size_of::<(u32,Arc<[u8]>)>()))
        .saturating_add(additions.capacity().saturating_mul(std::mem::size_of::<DmString>()));
    if retained>MAX_BYTES{return Err("portable range retained string plan budget".into());}
    Ok(StringPlan{assignments,additions,by_bytes,before,before_rows,entry_start:start,lookup_identity:None})
}
#[derive(Serialize,Deserialize)]
pub(super) struct PortableRange {
    pub version:u32,pub proof:String,pub physical_proof:String,
    pub recipe:dm_output::range_relocation::RangeRelocationRecipe,
    #[serde(deserialize_with="bounded_strings")]
    pub strings:Vec<StringRead>,
    #[serde(deserialize_with="bounded_emitted")]
    pub emitted:Vec<dm_output::object_directory::OwnedReference>,
    #[serde(default)]pub physical_artifact:Option<dm_store::Digest256>,
}
// Reject encoded count hints before reserving; unknown-length formats are
// capped before each element decode. Derived cache corruption is a miss.
pub(super) fn bounded_vec<'de,D,T,const LIMIT:usize>(deserializer:D)->Result<Vec<T>,D::Error>
where D:serde::Deserializer<'de>,T:Deserialize<'de> {
    struct Visitor<T,const LIMIT:usize>(std::marker::PhantomData<T>);
    impl<'de,T:Deserialize<'de>,const LIMIT:usize> serde::de::Visitor<'de> for Visitor<T,LIMIT> {
        type Value=Vec<T>;
        fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result {write!(f,"at most {LIMIT} range records")}
        fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error> {
            if seq.size_hint().is_some_and(|count|count>LIMIT){return Err(serde::de::Error::custom("portable range record count exceeds bound"));}
            let mut out=Vec::with_capacity(seq.size_hint().unwrap_or(0).min(LIMIT));
            while out.len()<LIMIT {match seq.next_element()?{Some(value)=>out.push(value),None=>return Ok(out)}}
            if seq.next_element::<serde::de::IgnoredAny>()?.is_some(){return Err(serde::de::Error::custom("portable range record count exceeds bound"));}
            Ok(out)
        }
    }
    deserializer.deserialize_seq(Visitor::<T,LIMIT>(std::marker::PhantomData))
}
fn bounded_string_bytes<'de,D:serde::Deserializer<'de>>(d:D)->Result<Arc<[u8]>,D::Error> {
    struct Bytes;
    impl<'de> serde::de::Visitor<'de> for Bytes {
        type Value=Arc<[u8]>;
        fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"bounded string bytes")}
        fn visit_bytes<E:serde::de::Error>(self,value:&[u8])->Result<Self::Value,E>{if value.len()>MAX_BYTES{return Err(E::custom("portable string bytes exceed bound"));}Ok(Arc::from(value))}
        fn visit_byte_buf<E:serde::de::Error>(self,value:Vec<u8>)->Result<Self::Value,E>{self.visit_bytes(&value)}
        fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{
            if seq.size_hint().is_some_and(|n|n>MAX_BYTES){return Err(serde::de::Error::custom("portable string bytes exceed bound"));}
            let mut bytes=Vec::with_capacity(seq.size_hint().unwrap_or(0).min(MAX_BYTES));
            while bytes.len()<MAX_BYTES{match seq.next_element::<u8>()?{Some(byte)=>bytes.push(byte),None=>return Ok(bytes.into())}}
            if seq.next_element::<serde::de::IgnoredAny>()?.is_some(){return Err(serde::de::Error::custom("portable string bytes exceed bound"));}Ok(bytes.into())
        }
    }
    d.deserialize_any(Bytes)
}
fn bounded_strings<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<StringRead>,D::Error>{bounded_vec::<D,StringRead,65536>(d)}
fn bounded_emitted<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<dm_output::object_directory::OwnedReference>,D::Error>{bounded_vec::<D,dm_output::object_directory::OwnedReference,1024>(d)}
pub(super) fn proof(semantic:&str,debug:&str)->Option<String> {
    crate::content_hash::compact(b"portable-procedure-range-v2",&(semantic,debug)).map(crate::content_hash::text)
}
fn table_kind(table:Table)->dm_output::range_relocation::TableKind {
    use dm_output::range_relocation::TableKind as Kind;
    match table {Table::String=>Kind::String,Table::Class=>Kind::Class,Table::Proc=>Kind::Procedure,
        Table::Variable=>Kind::Variable,Table::List=>Kind::List,Table::Resource=>Kind::Resource,Table::Instance=>Kind::Instance}
}
pub(super) fn owned(table:dm_output::object_directory::OwnedTable,id:u32,start:usize,end:usize)->Option<dm_output::object_directory::OwnedReference> {
    use dm_output::object_directory::{OwnedTable,OwnedReference};
    let id=id as usize;if id<start||id>=end{return None;}
    let mut ordinal=id-start;
    if matches!(table,OwnedTable::List|OwnedTable::Procedure)&&start<=0xffff&&id>0xffff{ordinal=ordinal.checked_sub(1)?;}
    Some(OwnedReference{table,ordinal:ordinal.try_into().ok()?})
}
impl Capture {
    pub fn code_sites(&self,source:&dm_output::wire_image::PhysicalRange)->Result<Vec<dm_output::range_relocation::RangeSite>,String> {
        use dm_output::range_relocation::{RangeSite,RangeTarget,RangeOperand,ListSiteEncoding};
        if self.failed||self.code.len()>MAX_SITES{return Err("portable range producer incomplete".into());}
        let mut sites=Vec::with_capacity(self.code.len());
        for read in &self.code {
            // Targets index actual range list slots, including a reserved hole;
            // operands use the core OwnedReference sentinel-aware ordinal rule.
            let ordinal=(read.list as usize).checked_sub(source.start().lists).filter(|ordinal|*ordinal<source.end().lists-source.start().lists)
                .and_then(|ordinal|u32::try_from(ordinal).ok()).ok_or("portable code list outside range")?;
            let operand=if let Some(symbol)=&read.symbol {
                if symbol.table==Table::List{return Err("portable symbolic list lookup unsupported".into());}
                RangeOperand::External{table:table_kind(symbol.table),key:serde_json::to_string(&(read.invocation,symbol)).map_err(|error|error.to_string())?}
            }else{RangeOperand::String{key:read.expected.to_string()}};
            sites.push(RangeSite{target:RangeTarget::List{ordinal,offset:read.offset,encoding:read.tag.map_or(ListSiteEncoding::Direct,|tag|ListSiteEncoding::Tagged{tag})},expected:read.expected,operand});
        }
        Ok(sites)
    }
}
#[derive(Serialize,Deserialize)]
enum SchemaKey {Class(String),OwnerList(Option<(String,u8)>),Resource(String),Variable(String),Procedure(String),AuthoredProcedure(crate::ProcKey),Instance(String)}
/// Exact authored occurrence/name pair, with length-prefix disambiguation.
pub(super) fn static_locator(key:&crate::ProcKey,name:&str)->String{format!("{}:{}:{}:{}",key.path.len(),key.path,key.occurrence,name)}
pub(super) fn scoped_variable_operand(operand:&dm_output::range_relocation::RangeOperand,keys:&[crate::ProcKey])->Option<(String,String)>{
 let dm_output::range_relocation::RangeOperand::External{key,..}=operand else{return None;};if key.starts_with("schema:"){return None;}
 let(ordinal,symbol):(u32,Symbol)=serde_json::from_str(key).ok()?;
 if symbol.table!=Table::Variable||symbol.key==dm_codegen_byond::BUILTIN_GLOBAL_VARS_SYMBOL{return None;}
 Some((static_locator(keys.get(ordinal as usize)?,&symbol.key),symbol.key))
}
/// Normalize only finalized, unambiguous assignment producers. Owner-list and
/// lexical/static variable lookups remain ordered timeline observations.
pub(super) fn named_operand(operand:&dm_output::range_relocation::RangeOperand)->Option<(&'static str,String)> {
 use dm_output::range_relocation::RangeOperand;
 let RangeOperand::External{key,..}=operand else{return None;};
 if let Some(key)=key.strip_prefix("schema:"){return match serde_json::from_str::<SchemaKey>(key).ok()? {
  SchemaKey::Class(key)=>Some(("classes",key)),SchemaKey::Resource(key)=>Some(("resources",key)),
  SchemaKey::Variable(key)=>Some(("globals",key)),SchemaKey::Procedure(key)=>Some(("procedures",key)),
  SchemaKey::Instance(key)=>Some(("instances",key)),_=>None,
 };}
 let (_,symbol):(u32,Symbol)=serde_json::from_str(key).ok()?;
 match symbol.table {Table::Resource=>Some(("resources",symbol.key)),Table::Proc=>Some(("procedures",symbol.key)),Table::Instance=>Some(("instances",symbol.key)),_=>None}
}
fn schema_key(key:&SchemaKey)->std::io::Result<String> {Ok(format!("schema:{}",serde_json::to_string(key).map_err(std::io::Error::other)?))}
fn invalid(message:impl std::fmt::Display)->std::io::Error {std::io::Error::new(std::io::ErrorKind::InvalidData,message.to_string())}
pub(super) fn finish(capture:Capture,source:&dm_output::wire_image::PhysicalRange,image:&dm_output::wire_image::WireImageBuilder,
    proof:String,physical_proof:String,emitted:&[usize],resources:&HashMap<String,u32>,globals:&Globals,reverse_globals:&mut ReverseGlobals<'_>,strings:&StringIndex,prefix:&PrefixProcedures,keys:&[crate::ProcKey])->Result<PortableRange,String> {
    use dm_output::{range_relocation::{RangeOperand,TableKind,RangeRelocationRecipe},object_directory::OwnedTable};
    if capture.failed||capture.procedures!=emitted.len(){return Err("portable range capture coverage incomplete".into());}
    let mut owners=HashMap::new();
    let class_path=|id:u32|->std::io::Result<String> {let class=image.class(id as usize)?;let bytes=image.string_value(class.path_string_id())?.ok_or_else(||invalid("portable class path missing"))?;Ok(std::str::from_utf8(&bytes).map_err(invalid)?.to_owned())};
    for (owner,id) in source.owner_list_observations(){let owner=owner.map(|(class,slot)|class_path(class).map(|path|(path,slot))).transpose().map_err(|error|error.to_string())?;
        let key=schema_key(&SchemaKey::OwnerList(owner)).map_err(|error|error.to_string())?;
        if owners.insert(id,key.clone()).is_some_and(|previous|previous!=key){return Err("portable owner list has ambiguous ownership".into());}}
    let reverse_account=Arc::new(dm_work::retained_memory::AllocationAccount::default());
    let mut resource_names=ReverseNames::new(resources,reverse_account.clone());
    let mut instance_names=ReverseNames::new(&strings.4,reverse_account);
    let mut requested_globals=HashSet::new();
    let mut sites=source.schema_sites(image,|table,id|{
        let key=match table {
            TableKind::Class=>SchemaKey::Class(class_path(id)?),
            TableKind::List=>return Ok(RangeOperand::External{table,key:owners.get(&id).cloned().ok_or_else(||invalid("portable prefix list has no owner slot"))?}),
            TableKind::Procedure=>SchemaKey::AuthoredProcedure(prefix.key(id,keys).cloned().ok_or_else(||invalid("portable external procedure lacks authored occurrence"))?),
            TableKind::Resource=>SchemaKey::Resource(resource_names.get(id).map(str::to_owned).ok_or_else(||invalid("portable resource name missing"))?),
            TableKind::Variable=>{requested_globals.insert(id);return Ok(RangeOperand::External{table,key:format!("capture-global:{id}")});},
            TableKind::Instance=>SchemaKey::Instance(instance_names.get(id).map(str::to_owned).ok_or_else(||invalid("portable instance name missing"))?),
            _=>return Err(invalid("unsupported portable schema external operand")),
        };Ok(RangeOperand::External{table,key:schema_key(&key)?})
    }).map_err(|error|error.to_string())?;
    // Reverse physical observations demand one producer traversal and retain
    // only names for IDs actually consumed by this range, never a full map.
    if !requested_globals.is_empty(){
        if !std::ptr::eq(globals,reverse_globals.source){return Err("portable reverse global producer mismatch".into());}
        reverse_globals.prepare()?;
        let mut fallback=HashMap::<u32,String>::new();let mut bytes=0usize;
        if reverse_globals.index.is_none(){globals.visit(&mut|key,id|{if requested_globals.contains(id)&&fallback.get(id).is_none_or(|old|key<old.as_str()){
            let previous=fallback.get(id).map_or(0,|name|name.len()+64);let next=bytes.saturating_sub(previous).saturating_add(key.len()+64);
            if next>MAX_BYTES{return Err("portable reverse global observation bound".into());}
            fallback.insert(*id,key.to_owned());bytes=next;
        }Ok(())})?;}
        let names=reverse_globals.index.as_ref().unwrap_or(&fallback);
        for site in &mut sites{if let RangeOperand::External{table:TableKind::Variable,key}=&mut site.operand{
            let id=key.strip_prefix("capture-global:").ok_or("portable global capture locator")?.parse::<u32>().map_err(|_|"portable global capture ID")?;
            *key=schema_key(&SchemaKey::Variable(names.get(&id).cloned().ok_or("portable global name missing")?)).map_err(|e|e.to_string())?;
        }}
    }
    sites.extend(capture.code_sites(source)?);
    let dictionary:HashSet<_>=capture.strings.iter().map(|read|read.old).collect();
    for site in &sites {if let RangeOperand::String{key}=&site.operand {
        let old=key.parse::<u32>().map_err(|_|"portable string operand malformed")?;
        if !dictionary.contains(&old){return Err("portable string recipe coverage incomplete".into());}
    }}
    let mut prefix_bytes=0usize;
    let owner_prefixes=source.owner_prefix_reads(image).map_err(|error|error.to_string())?.into_iter().map(|(patch,expected)| {
        let members=expected.iter().map(|id| {
            let key=prefix.key(*id,keys).ok_or_else(||invalid("portable prefix member has no exact authored occurrence"))?;
            prefix_bytes=prefix_bytes.saturating_add(key.path.len()+128);
            if prefix_bytes>MAX_BYTES{return Err(invalid("portable prefix semantic recipe exceeds bound"));}
            Ok(RangeOperand::External{table:TableKind::Procedure,key:schema_key(&SchemaKey::AuthoredProcedure(key.clone()))?})
        }).collect::<std::io::Result<Vec<_>>>()?;
        Ok(dm_output::range_relocation::OwnerPrefixRecipe{patch,expected,members})
    }).collect::<std::io::Result<Vec<_>>>().map_err(|error|error.to_string())?;
    let recipe=RangeRelocationRecipe::new(source,sites).and_then(|recipe|recipe.with_owner_prefixes(owner_prefixes)).map_err(|error|error.to_string())?;
    let emitted=emitted.iter().map(|id|u32::try_from(*id).ok().and_then(|id|owned(OwnedTable::Procedure,id,source.start().procs,source.end().procs))
        .ok_or("portable emitted procedure outside range")).collect::<Result<Vec<_>,_>>()?;
    Ok(PortableRange{version:2,proof,physical_proof,recipe,strings:capture.strings,emitted,physical_artifact:None})
}
pub(super) fn resolve(operand:&dm_output::range_relocation::RangeOperand,start:usize,end:usize,invocations:&canonical::InvocationView<'_>,
    image:&dm_output::wire_image::WireImageBuilder,classes:&ClassPaths,resources:&HashMap<String,u32>,globals:&Globals,procedures:&ProcedureIds,
    index:&StringIndex,strings:&StringPlan,prefix:&PrefixProcedures)->std::io::Result<u32> {
    resolve_with_authored(operand,start,end,invocations,image,classes,resources,globals,procedures,index,strings,|key|prefix.id(key))
}
/// Resolve current authored assignments through the same source-ordered producer overlay.
pub(super) fn needs_virtual_owner_image(operand:&dm_output::range_relocation::RangeOperand)->bool{
 if let dm_output::range_relocation::RangeOperand::External{key,..}=operand{if let Some(key)=key.strip_prefix("schema:"){return match serde_json::from_str::<SchemaKey>(key){Ok(SchemaKey::OwnerList(_))=>true,Ok(_)=>false,Err(_)=>true};}}false
}
pub(super) fn resolve_with_authored(operand:&dm_output::range_relocation::RangeOperand,start:usize,end:usize,invocations:&canonical::InvocationView<'_>,
    image:&dm_output::wire_image::WireImageBuilder,classes:&ClassPaths,resources:&HashMap<String,u32>,globals:&Globals,procedures:&ProcedureIds,
    index:&StringIndex,strings:&StringPlan,mut authored:impl FnMut(&crate::ProcKey)->Option<u32>)->std::io::Result<u32>{
    use dm_output::range_relocation::RangeOperand;
    match operand {
        RangeOperand::String{key}=>strings.assignments.get(&key.parse::<u32>().map_err(invalid)?).copied().ok_or_else(||invalid("portable string assignment missing")),
        RangeOperand::External{key,..}=> {
            let current=if let Some(key)=key.strip_prefix("schema:") {
                match serde_json::from_str::<SchemaKey>(key).map_err(invalid)? {
                    SchemaKey::Class(path)=>classes.get(&path).map_err(invalid)?,
                    SchemaKey::OwnerList(Some((path,slot)))=>classes.get(&path).map_err(invalid)?.map(|class|image.class(class as usize)).transpose()?.and_then(|class|match slot{0=>Some(class.verb_list_id()),1=>Some(class.proc_list_id()),_=>None}),
                    SchemaKey::OwnerList(None)=>Some(image.world().proc_list_id()),
                    SchemaKey::Resource(key)=>resources.get(&key).copied(),SchemaKey::Variable(key)=>globals.get(&key).map_err(invalid)?,
                    SchemaKey::Procedure(key)=>procedures.get(&key).map_err(invalid)?,SchemaKey::AuthoredProcedure(key)=>authored(&key),SchemaKey::Instance(key)=>index.4.get(&key).copied(),
                }
            }else {
                let (ordinal,symbol): (u32,Symbol)=serde_json::from_str(key).map_err(invalid)?;
                let at=start.checked_add(ordinal as usize).filter(|at|*at<end).ok_or_else(||invalid("portable invocation outside range"))?;
                match symbol.table {
                    Table::Class=>class_link_id(image,classes,&symbol.key).map_err(invalid)?,Table::Resource=>resources.get(&symbol.key).copied(),
                    Table::Variable if symbol.key==dm_codegen_byond::BUILTIN_GLOBAL_VARS_SYMBOL=>index.5,
                    Table::Variable=>match invocations.summary(at)?.static_ids.get(&symbol.key).copied(){Some(id)=>Some(id),None=>globals.get(&symbol.key).map_err(invalid)?},
                    Table::Proc=>procedures.get(&symbol.key).map_err(invalid)?,Table::Instance=>index.4.get(&symbol.key).copied(),_=>None,
                }
            };current.ok_or_else(||invalid("portable external symbol no longer resolved"))
        }
        _=>Err(invalid("portable operand must be resolved by output core")),
    }
}

/// Aggregate inputs derive solely from current existing child query licenses.
/// Relative invocation counts and exact debug roots preserve source partitioning.
pub(super) fn aggregate_inputs(graph:&crate::ProjectProcedureGraph,context:&crate::project_graph::BindingContextProof,children:&[([u8;32],String)],provenance:&[(usize,String)])->Option<([u8;32],String)>{
 if children.len()<2||children.len()>64||children.len()!=provenance.len(){return None;}
 let source=crate::content_hash::compact(b"dm-aggregate-current-provenance-v1",provenance)?;
 let key=graph.aggregate_projection_key(context,children,source)?;
 let roots:Vec<_>=children.iter().map(|(_,root)|root.as_str()).collect();
 Some((key,crate::content_hash::text(crate::content_hash::compact(b"dm-aggregate-semantic-children-v1",&roots)?)))
}
