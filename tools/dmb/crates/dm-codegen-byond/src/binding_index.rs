//! Invocation-local indexes over a frozen shared declaration snapshot.
//! They are accelerators, never portable memo identity or semantic result data.
use crate::SharedLowerBindings;
use std::collections::HashMap;
use std::sync::Arc;

/// Immutable owner-query payload, shared by eager and durable binding sources.
#[derive(Clone,Debug,Default,Eq,PartialEq,serde::Serialize,serde::Deserialize)]
pub struct OwnerSemanticBindings {
 pub types:crate::CompactMap<String,String>,pub globals:crate::CompactMap<String,String>,pub fields:crate::CompactSet<String>,
 pub procs:crate::CompactMap<String,String>,pub known_procs:crate::CompactSet<String>,pub returns:crate::CompactMap<String,String>,
 pub static_types:crate::CompactMap<String,String>,pub parent:Option<String>,
}
/// The lease keeps decoded payload residency charged even after cache eviction.
#[derive(Clone)]
pub struct OwnerBindingGuard {inner:Arc<LeasedOwnerBindings>}
struct LeasedOwnerBindings{data:OwnerSemanticBindings,_lease:Arc<dyn std::any::Any+Send+Sync>}
impl OwnerBindingGuard {
 pub fn new(data:OwnerSemanticBindings,lease:Arc<dyn std::any::Any+Send+Sync>)->Self{Self{inner:Arc::new(LeasedOwnerBindings{data,_lease:lease})}}
 pub fn row(&self)->&OwnerSemanticBindings{&self.inner.data}
}
#[derive(Clone,Debug,PartialEq,Eq,serde::Serialize,serde::Deserialize)]
pub struct OwnerBindingReceipt {pub root:[u8;32],pub physical:bool,pub parent:Option<String>}
/// Complete pinned owner-directory facts; unknown legacy receipts remain None.
#[derive(Clone,Debug,PartialEq,Eq)]
pub enum OwnerFieldReceipt {Absent,Present{root:[u8;32],parent:Option<String>}}
/// Maximum temporary storage for the bounded shared chain walk, excluding
/// source-owned descriptor metadata. No owner payload is requested.
pub const OWNER_FIELD_CHAIN_SCRATCH_BYTES:usize=40*1024;
#[derive(Clone,Copy)]
pub enum OwnerChainRole {Fields,Semantic}
#[derive(Clone,Copy)]
pub struct OwnerChainIdentity {pub root:[u8;32],pub depth:u8}
pub struct OwnerChainMemoEntry {pub key:[u8;32],pub identity:OwnerChainIdentity}
pub struct OwnerChainWalk {pub identity:Option<OwnerChainIdentity>,pub entries:Vec<OwnerChainMemoEntry>}
pub fn owner_chain_key(role:OwnerChainRole,owner:&str)->[u8;32]{
 use sha2::{Digest,Sha256};let mut hash=Sha256::new();hash.update(b"owner-chain-key-v2");hash.update([match role{OwnerChainRole::Fields=>0,OwnerChainRole::Semantic=>1}]);hash.update(owner.as_bytes());hash.finalize().into()
}
/// One bounded source walk for both roles. Completed suffixes are independent
/// source DAG nodes; a cached suffix retains its exact depth policy.
pub fn owner_chain_walk<R:OwnerBindingResolver+?Sized>(source:&R,role:OwnerChainRole,owner:&str,mut lookup:impl FnMut(&[u8;32])->Option<Option<OwnerChainIdentity>>)->Result<OwnerChainWalk,String>{
 use sha2::{Digest,Sha256};
 fn text(hash:&mut Sha256,value:&str){hash.update((value.len()as u64).to_le_bytes());hash.update(value.as_bytes());}
 let unknown=||OwnerChainWalk{identity:None,entries:Vec::new()};
 if owner.len()>16384{return Ok(unknown());}
 let mut current=owner.to_owned();let mut entries=Vec::<OwnerChainMemoEntry>::with_capacity(64);
 let suffix;
 loop{
  let key=owner_chain_key(role,&current);
  if entries.iter().any(|entry|entry.key==key){return Ok(unknown());}
  if let Some(saved)=lookup(&key){match saved{Some(saved)if entries.len()+saved.depth as usize<=64=>{suffix=saved;break},_=>return Ok(unknown())}}
  if entries.len()>=64{return Ok(unknown());}
  let receipt=match role{OwnerChainRole::Fields=>source.field_receipt(&current)?,OwnerChainRole::Semantic=>source.semantic_receipt(&current)?};
  let Some(OwnerFieldReceipt::Present{root,parent})=receipt else{return Ok(unknown())};
  let mut node=Sha256::new();node.update(b"owner-chain-node-v2");node.update([match role{OwnerChainRole::Fields=>0,OwnerChainRole::Semantic=>1}]);text(&mut node,&current);node.update(root);
  match &parent{Some(parent)if parent.len()<=16384=>{node.update([1]);text(&mut node,parent);},None=>node.update([0]),_=>return Ok(unknown())}
  entries.push(OwnerChainMemoEntry{key,identity:OwnerChainIdentity{root:node.finalize().into(),depth:0}});
  match parent{Some(parent)=>current=parent,None=>{suffix=OwnerChainIdentity{root:Sha256::digest(b"owner-chain-end-v2").into(),depth:0};break}}
 }
 let mut tail=suffix;
 for entry in entries.iter_mut().rev(){let mut hash=Sha256::new();hash.update(b"owner-chain-link-v2");hash.update(entry.identity.root);hash.update(tail.root);tail=OwnerChainIdentity{root:hash.finalize().into(),depth:tail.depth+1};entry.identity=tail;}
 Ok(OwnerChainWalk{identity:Some(tail),entries})
}
pub fn owner_field_chain_identity<R:OwnerBindingResolver+?Sized>(source:&R,owner:&str)->Result<Option<[u8;32]>,String>{Ok(owner_chain_walk(source,OwnerChainRole::Fields,owner,|_|None)?.identity.map(|identity|identity.root))}
pub trait OwnerBindingResolver:Send+Sync {
 fn field_receipt(&self,_owner:&str)->Result<Option<OwnerFieldReceipt>,String>{Ok(None)}
 fn field_chain_identity(&self,owner:&str)->Result<Option<[u8;32]>,String>{owner_field_chain_identity(self,owner)}
 fn semantic_receipt(&self,_owner:&str)->Result<Option<OwnerFieldReceipt>,String>{Ok(None)}
 fn semantic_chain_identity(&self,owner:&str)->Result<Option<[u8;32]>,String>{Ok(owner_chain_walk(self,OwnerChainRole::Semantic,owner,|_|None)?.identity.map(|identity|identity.root))}
 /// Metadata is authenticated by the same pinned immutable descriptor as rows.
 /// Unknown legacy representations are errors, not negative owner facts.
 fn receipt(&self,_owner:&str)->Result<Option<OwnerBindingReceipt>,String>{Err("compact owner topology unavailable".into())}
 fn identity(&self)->&str;
 fn resolve(&self,owner:&str)->Result<Option<OwnerBindingGuard>,String>;
 fn retained_bytes(&self)->usize;
}
#[derive(Clone,Default)]
pub struct LazyOwnerBindings {pub resolver:Option<Arc<dyn OwnerBindingResolver>>,error:Arc<std::sync::Mutex<Option<String>>>}
impl LazyOwnerBindings {
 pub fn new(resolver:Arc<dyn OwnerBindingResolver>)->Self{Self{resolver:Some(resolver),..Default::default()}}
 pub fn error(&self)->Option<String>{self.error.lock().unwrap_or_else(|e|e.into_inner()).clone()}
 pub fn record_error(&self,error:String){let mut stored=self.error.lock().unwrap_or_else(|e|e.into_inner());if stored.is_none(){*stored=Some(error);}}
 pub fn retained_bytes(&self)->usize{self.resolver.as_ref().map_or(0,|source|source.retained_bytes())}
}
impl std::fmt::Debug for LazyOwnerBindings{fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{f.debug_tuple("LazyOwnerBindings").field(&self.resolver.as_ref().map(|s|s.identity())).finish()}}
impl PartialEq for LazyOwnerBindings{fn eq(&self,other:&Self)->bool{self.resolver.as_ref().map(|s|s.identity())==other.resolver.as_ref().map(|s|s.identity())}}
impl Eq for LazyOwnerBindings{}
impl SharedLowerBindings {
 /// Explicit missing/error distinction; a returned guard owns its row lifetime.
 pub fn owner_bindings(&self,owner:&str)->Result<Option<OwnerBindingGuard>,String>{
  if let Some(source)=&self.lazy_owners.resolver{
   if !self.member_types.is_empty()||!self.member_globals.is_empty()||!self.known_member_fields.is_empty()||!self.member_procs.is_empty()||!self.known_member_procs.is_empty()||!self.member_proc_return_types.is_empty()||!self.parent_types.is_empty(){return Err("immutable lazy owner bindings mixed with mutable eager rows".into());}
   return source.resolve(owner);
  }
  if !self.member_types.contains_key(owner)&&!self.member_globals.contains_key(owner)&&!self.known_member_fields.contains_key(owner)&&!self.member_procs.contains_key(owner)&&!self.known_member_procs.contains_key(owner)&&!self.member_proc_return_types.contains_key(owner)&&!self.parent_types.contains_key(owner){return Ok(None);}
  let data=OwnerSemanticBindings{types:self.member_types.get(owner).cloned().unwrap_or_default(),globals:self.member_globals.get(owner).cloned().unwrap_or_default(),fields:self.known_member_fields.get(owner).cloned().unwrap_or_default(),procs:self.member_procs.get(owner).cloned().unwrap_or_default(),known_procs:self.known_member_procs.get(owner).cloned().unwrap_or_default(),returns:self.member_proc_return_types.get(owner).cloned().unwrap_or_default(),parent:self.parent_types.get(owner).cloned(),..Default::default()};
  Ok(Some(OwnerBindingGuard::new(data,Arc::new(()))))
 }
}

/// A prepared name oracle for the computed-receiver class-global shortcut.
///
/// The strong source guard keeps the allocation alive and prevents safe in-place
/// mutation. `Arc::make_mut` creates another allocation; replacing or removing
/// shared bindings also stops index use. Public binding maps remain mutable.
#[derive(Clone, Default)]
pub struct PreparedMemberGlobals {
    inner: Option<Arc<MemberGlobalIndex>>,
}

struct MemberGlobalIndex {
    source: Arc<SharedLowerBindings>,
    names: HashMap<String, MemberGlobalEntry>,
    oracle: Option<im::OrdMap<String,Option<String>>>,
}

enum MemberGlobalEntry {
    Unique(String),
    Ambiguous,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MemberGlobalResolution<'a> {
    Unique(&'a str),
    Ambiguous,
    Absent,
}

impl PreparedMemberGlobals {
    /// Prepare once after the shared declaration snapshot is frozen, then clone
    /// this cheap handle into procedure binding frames. Work is O(64F + G) for
    /// F declared field entries and G direct global entries, with O(N) retained
    /// names; each guarded lookup is expected O(1).
    pub fn new(source: Arc<SharedLowerBindings>) -> Self {
        let mut names = HashMap::new();
        if let Some(oracle)=&source.member_global_oracle {
            // Share the authoritative persistent reduction. Preparation must
            // not clone every unchanged name into another flat lookup table.
            let oracle=Some(oracle.clone());
            return Self{inner:Some(Arc::new(MemberGlobalIndex{source,names,oracle}))};
        }
        for (owner, fields) in &source.known_member_fields {
            for name in fields {
                if names.contains_key(name) {
                    // A blocking instance declaration is final for this name.
                    continue;
                }
                // Match the original oracle: an instance field with no reachable
                // class-global slot blocks this name, including untyped fields.
                if member_global(&source, owner, name).is_none() {
                    names.insert(name.clone(), MemberGlobalEntry::Ambiguous);
                }
            }
        }
        for members in source.member_globals.values() {
            for (name, symbol) in members {
                let entry = names
                    .entry(name.clone())
                    .or_insert_with(|| MemberGlobalEntry::Unique(symbol.clone()));
                if matches!(&*entry, MemberGlobalEntry::Unique(previous) if previous != symbol) {
                    *entry = MemberGlobalEntry::Ambiguous;
                }
            }
        }
        Self {
            inner: Some(Arc::new(MemberGlobalIndex { source, names, oracle:None })),
        }
    }

    pub fn oracle(&self)->im::OrdMap<String,Option<String>>{self.inner.as_ref().map(|index|index.oracle.clone().unwrap_or_else(||index.names.iter().map(|(name,value)|(name.clone(),match value{MemberGlobalEntry::Unique(symbol)=>Some(symbol.clone()),MemberGlobalEntry::Ambiguous=>None})).collect())).unwrap_or_default()}

    /// `None` means no valid accelerator: the caller must use its raw oracle.
    /// `Some(Absent)` is a valid negative lookup in this exact frozen snapshot.
    pub(crate) fn resolve<'a>(
        &'a self,
        source: &Arc<SharedLowerBindings>,
        name: &str,
    ) -> Option<MemberGlobalResolution<'a>> {
        let index = self.inner.as_ref()?;
        if !Arc::ptr_eq(&index.source, source) {
            return None;
        }
        if let Some(oracle)=&index.oracle{return Some(match oracle.get(name){
            Some(Some(symbol))=>MemberGlobalResolution::Unique(symbol),
            Some(None)=>MemberGlobalResolution::Ambiguous,
            None=>MemberGlobalResolution::Absent,
        });}
        Some(match index.names.get(name) {
            Some(MemberGlobalEntry::Unique(symbol)) => MemberGlobalResolution::Unique(symbol),
            Some(MemberGlobalEntry::Ambiguous) => MemberGlobalResolution::Ambiguous,
            None => MemberGlobalResolution::Absent,
        })
    }
}

impl std::fmt::Debug for PreparedMemberGlobals {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PreparedMemberGlobals")
            .field(
                "names",
                &self.inner.as_ref().map_or(0, |index| index.oracle.as_ref().map_or(index.names.len(),im::OrdMap::len)),
            )
            .finish()
    }
}

// Preparation is not a semantic binding field. Adding/removing an accelerator
// must not make equal LowerBindings inputs unequal or invalidate Salsa results.
impl PartialEq for PreparedMemberGlobals {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}
impl Eq for PreparedMemberGlobals {}

/// Shared raw member resolution used by both normal lookup and index creation.
/// Modified instances, inherited aliases and the depth bound retain their exact
/// existing meaning. This function does not observe dependencies itself.
pub(crate) fn member_global<'a>(
    source: &'a SharedLowerBindings,
    owner: &str,
    name: &str,
) -> Option<&'a str> {
    let mut path = source
        .modified_instances
        .get(owner)
        .map(String::as_str)
        .unwrap_or(owner);
    for _ in 0..64 {
        if let Some(symbol) = source
            .member_globals
            .get(path)
            .and_then(|members| members.get(name))
        {
            return Some(symbol);
        }
        path = source.parent_types.get(path)?;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BindingFact, FactValue, LowerBindings};
    use std::collections::BTreeSet;

    fn snapshot() -> Arc<SharedLowerBindings> {
        Arc::new(SharedLowerBindings {
            member_globals: ([
                (
                    "/datum/base".into(),
                    ([
                        ("inherited".into(), "inherited_slot".into()),
                        ("same_alias".into(), "alias_slot".into()),
                        ("different_alias".into(), "first_slot".into()),
                        ("collision".into(), "collision_slot".into()),
                    ]).into_iter().collect(),
                ),
                (
                    "/datum/other".into(),
                    ([
                        ("same_alias".into(), "alias_slot".into()),
                        ("different_alias".into(), "second_slot".into()),
                    ]).into_iter().collect(),
                ),
            ]).into_iter().collect(),
            known_member_fields: ([
                ("/datum/child".into(), (["inherited".into()]).into_iter().collect()),
                (
                    "/datum/modified".into(),
                    (["inherited".into()]).into_iter().collect(),
                ),
                (
                    "/datum/instance".into(),
                    (["collision".into(), "instance_only".into()]).into_iter().collect(),
                ),
            ]).into_iter().collect(),
            parent_types: ([("/datum/child".into(), "/datum/base".into())]).into_iter().collect(),
            modified_instances: HashMap::from([("/datum/modified".into(), "/datum/child".into())]),
            ..Default::default()
        })
    }

    fn fact(bindings: &LowerBindings, name: &str) -> FactValue {
        bindings.binding_fact(&BindingFact::UniqueMemberGlobal(name.into()))
    }

    #[test]
    fn prepared_member_globals_match_inheritance_alias_and_ambiguity_oracle() {
        let shared = snapshot();
        let raw = LowerBindings {
            shared: Some(Arc::clone(&shared)),
            ..Default::default()
        };
        let prepared = LowerBindings {
            shared: Some(Arc::clone(&shared)),
            prepared_member_globals: PreparedMemberGlobals::new(Arc::clone(&shared)),
            ..Default::default()
        };
        for name in [
            "inherited",
            "same_alias",
            "different_alias",
            "collision",
            "instance_only",
            "missing",
        ] {
            assert_eq!(fact(&prepared, name), fact(&raw, name), "{name}");
        }
        assert_eq!(
            fact(&prepared, "inherited"),
            FactValue::Text("inherited_slot".into())
        );
        assert_eq!(
            fact(&prepared, "same_alias"),
            FactValue::Text("alias_slot".into())
        );
        for name in ["different_alias", "collision", "instance_only", "missing"] {
            assert_eq!(fact(&prepared, name), FactValue::Absent, "{name}");
        }
        assert_eq!(
            prepared
                .prepared_member_globals
                .resolve(&shared, "collision"),
            Some(MemberGlobalResolution::Ambiguous)
        );
        assert_eq!(
            prepared.prepared_member_globals.resolve(&shared, "missing"),
            Some(MemberGlobalResolution::Absent)
        );
    }

    #[test]
    fn prepared_member_globals_make_mut_and_parent_changes_cannot_reuse_stale_values() {
        let shared = snapshot();
        let mut bindings = LowerBindings {
            prepared_member_globals: PreparedMemberGlobals::new(Arc::clone(&shared)),
            shared: Some(shared),
            ..Default::default()
        };
        assert!(
            Arc::get_mut(bindings.shared.as_mut().unwrap()).is_none(),
            "strong guard must freeze its snapshot"
        );
        assert_eq!(
            fact(&bindings, "inherited"),
            FactValue::Text("inherited_slot".into())
        );
        Arc::make_mut(bindings.shared.as_mut().unwrap())
            .parent_types
            .remove("/datum/child");
        assert!(bindings
            .prepared_member_globals
            .resolve(bindings.shared.as_ref().unwrap(), "inherited")
            .is_none());
        assert_eq!(fact(&bindings, "inherited"), FactValue::Absent);
        Arc::make_mut(bindings.shared.as_mut().unwrap())
            .parent_types
            .insert("/datum/child".into(), "/datum/base".into());
        assert_eq!(
            fact(&bindings, "inherited"),
            FactValue::Text("inherited_slot".into())
        );
        Arc::make_mut(bindings.shared.as_mut().unwrap())
            .known_member_fields
            .insert(
                "/datum/new_instance".into(),
                (["inherited".into()]).into_iter().collect(),
            );
        assert_eq!(fact(&bindings, "inherited"), FactValue::Absent);
    }

    #[test]
    fn prepared_member_globals_replacement_and_removal_fall_back_to_current_snapshot() {
        let shared = snapshot();
        let mut bindings = LowerBindings {
            prepared_member_globals: PreparedMemberGlobals::new(Arc::clone(&shared)),
            shared: Some(shared),
            ..Default::default()
        };
        bindings.shared = Some(Arc::new(SharedLowerBindings {
            member_globals: ([(
                "/datum/replacement".into(),
                ([("inherited".into(), "replacement_slot".into())]).into_iter().collect(),
            )]).into_iter().collect(),
            ..Default::default()
        }));
        assert_eq!(
            fact(&bindings, "inherited"),
            FactValue::Text("replacement_slot".into())
        );
        bindings.shared = None;
        assert_eq!(fact(&bindings, "inherited"), FactValue::Absent);
    }

    #[test]
    fn prepared_member_globals_clone_equality_and_serde_keep_cache_out_of_identity() {
        let shared = snapshot();
        let raw = LowerBindings {
            shared: Some(Arc::clone(&shared)),
            ..Default::default()
        };
        let bindings = LowerBindings {
            prepared_member_globals: PreparedMemberGlobals::new(Arc::clone(&shared)),
            shared: Some(Arc::clone(&shared)),
            ..Default::default()
        };
        assert_eq!(
            bindings, raw,
            "preparation must not change semantic equality"
        );
        let cloned = bindings.clone();
        assert_eq!(fact(&cloned, "inherited"), fact(&bindings, "inherited"));
        assert_eq!(
            serde_json::to_vec(&bindings).unwrap(),
            serde_json::to_vec(&raw).unwrap()
        );
        let mut restored: LowerBindings =
            serde_json::from_slice(&serde_json::to_vec(&bindings).unwrap()).unwrap();
        assert!(restored.shared.is_none());
        assert!(restored.prepared_member_globals.inner.is_none());
        assert_eq!(fact(&restored, "inherited"), FactValue::Absent);
        restored.shared = Some(Arc::new(
            serde_json::from_slice(&serde_json::to_vec(shared.as_ref()).unwrap()).unwrap(),
        ));
        assert_eq!(fact(&restored, "inherited"), fact(&bindings, "inherited"));
    }

    #[test]
    fn prepared_member_globals_preserve_parent_cycle_and_depth_bound() {
        let mut shared = SharedLowerBindings::default();
        shared.member_globals.insert(
            "/datum/base".into(),
            ([("bounded".into(), "bounded_slot".into())]).into_iter().collect(),
        );
        shared
            .known_member_fields
            .insert("/datum/cycle".into(), (["bounded".into()]).into_iter().collect());
        shared
            .parent_types
            .insert("/datum/cycle".into(), "/datum/cycle".into());
        for index in 0..64 {
            shared.parent_types.insert(
                format!("/datum/level{index}"),
                if index == 63 {
                    "/datum/base".into()
                } else {
                    format!("/datum/level{}", index + 1)
                },
            );
        }
        shared
            .known_member_fields
            .insert("/datum/level0".into(), (["bounded".into()]).into_iter().collect());
        let shared = Arc::new(shared);
        let bindings = LowerBindings {
            shared: Some(Arc::clone(&shared)),
            prepared_member_globals: PreparedMemberGlobals::new(Arc::clone(&shared)),
            ..Default::default()
        };
        assert_eq!(fact(&bindings, "bounded"), FactValue::Absent);
        assert_eq!(member_global(&shared, "/datum/level0", "bounded"), None);
        assert_eq!(
            member_global(&shared, "/datum/level1", "bounded"),
            Some("bounded_slot")
        );
    }
}

/// Shared declaration domains backed by complete pinned producer maps.
/// Local lexical bindings remain resident and take precedence at the caller.
#[derive(Clone,Default)]
pub struct LazyDeclarationBindings {source:Option<Arc<DeclarationDomains>>,error:Arc<std::sync::Mutex<Option<String>>>}
struct DeclarationDomains {identity:String,globals:dm_store::AddressedMap<u32>,types:dm_store::AddressedMap<String>,procedures:Option<dm_store::AddressedMap<u32>>}
impl LazyDeclarationBindings {
 pub fn new(identity:String,globals:dm_store::AddressedMap<u32>,types:dm_store::AddressedMap<String>)->Self{Self{source:Some(Arc::new(DeclarationDomains{identity,globals,types,procedures:None})),..Default::default()}}
 pub fn identity(&self)->Option<&str>{self.source.as_ref().map(|source|source.identity.as_str())}
 pub fn with_procedures(mut self,procedures:dm_store::AddressedMap<u32>)->Result<Self,String>{let old=self.source.as_ref().ok_or("procedure domains require declaration source")?;self.source=Some(Arc::new(DeclarationDomains{identity:old.identity.clone(),globals:old.globals.clone(),types:old.types.clone(),procedures:Some(procedures)}));Ok(self)}
 pub fn procedures(&self)->Option<&dm_store::AddressedMap<u32>>{self.source.as_ref()?.procedures.as_ref()}
 pub fn has_global_proc(&self,name:&str)->Result<bool,String>{self.procedures().ok_or("lazy procedure declarations unavailable")?.get(&format!("/proc/{name}")).map(|value|value.is_some()).map_err(|error|error.to_string())}
 pub fn maps(&self)->Option<(&dm_store::AddressedMap<u32>,&dm_store::AddressedMap<String>)>{self.source.as_ref().map(|source|(&source.globals,&source.types))}
 pub fn has_global(&self,name:&str)->Result<bool,String>{self.source.as_ref().ok_or("lazy declaration domains unavailable")?.globals.get(name).map(|value|value.is_some()).map_err(|error|error.to_string())}
 pub fn global_type(&self,name:&str)->Result<Option<String>,String>{self.source.as_ref().ok_or("lazy declaration domains unavailable")?.types.get(name).map_err(|error|error.to_string())}
 pub fn error(&self)->Option<String>{self.error.lock().unwrap_or_else(|error|error.into_inner()).clone()}
 pub fn record_error(&self,error:String){let mut stored=self.error.lock().unwrap_or_else(|error|error.into_inner());if stored.is_none(){*stored=Some(error);}}
 pub fn retained_bytes(&self)->usize{std::mem::size_of::<Self>()+self.source.as_ref().map_or(0,|source|std::mem::size_of::<DeclarationDomains>()+source.identity.capacity()+source.globals.retained_bytes()+source.types.retained_bytes()+source.procedures.as_ref().map_or(0,dm_store::AddressedMap::retained_bytes))+self.error().map_or(0,|error|error.capacity())}
}
impl std::fmt::Debug for LazyDeclarationBindings{fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{f.debug_tuple("LazyDeclarationBindings").field(&self.identity()).finish()}}
impl PartialEq for LazyDeclarationBindings{fn eq(&self,other:&Self)->bool{self.identity()==other.identity()}}
impl Eq for LazyDeclarationBindings{}
