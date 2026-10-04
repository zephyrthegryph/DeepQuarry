//! Semantic input deltas feed the graph reverse index before any procedure
//! payload restoration. Allocation IDs and default wire values are excluded.
use super::*;
use dm_codegen_byond::BindingFact as F;
pub(crate) struct DeclarationInputs {
    revision:String,
    private_frames_identity:Option<[u8;32]>,
    private_frames:Option<super::invocation_directory::PrivateFrameRoster>,
    generated:Option<crate::bootstrap::initializer_pipeline::InitializerReaders>,
    shared:Arc<SharedLowerBindings>,
    overlays:BTreeMap<crate::ProcKey,Arc<InvocationOverlay>>,
    initializer_names:Globals,
}
fn changed_set<T:Ord+Clone>(old:&BTreeSet<T>,new:&BTreeSet<T>)->BTreeSet<T> {old.symmetric_difference(new).cloned().collect()}
fn changed_map<T:PartialEq>(old:&HashMap<String,T>,new:&HashMap<String,T>)->BTreeSet<String> {
    old.keys().chain(new.keys()).filter(|key|old.get(*key)!=new.get(*key)).cloned().collect()
}
fn changed_persistent_map<T:PartialEq+Clone>(old:&im::OrdMap<String,T>,new:&im::OrdMap<String,T>)->BTreeSet<String> {
    use im::ordmap::DiffItem;
    old.diff(new).map(|change|match change {DiffItem::Add(key,_)|DiffItem::Remove(key,_)=>key.clone(),DiffItem::Update {new:(key,_),..}=>key.clone()}).collect()
}
fn changed_members<T:PartialEq+Clone>(old:&im::OrdMap<String,dm_codegen_byond::CompactMap<String,T>>,new:&im::OrdMap<String,dm_codegen_byond::CompactMap<String,T>>)->BTreeSet<String> {
    use im::ordmap::DiffItem;let mut names=BTreeSet::new();
    // Shared persistent subtrees are skipped by the diff iterator.
    for change in old.diff(new) {match change {
        DiffItem::Update {old:(_,old),new:(_,new)}=>names.extend(old.keys().chain(new.keys()).filter(|key|old.get(*key)!=new.get(*key)).cloned()),
        DiffItem::Add(_,members)|DiffItem::Remove(_,members)=>names.extend(members.keys().cloned()),
    }}names
}
fn changed_inventories(old:&im::OrdMap<String,dm_codegen_byond::CompactSet<String>>,new:&im::OrdMap<String,dm_codegen_byond::CompactSet<String>>)->BTreeSet<String> {
    use im::ordmap::DiffItem;let mut names=BTreeSet::new();
    for change in old.diff(new) {match change {
        DiffItem::Update {old:(_,old),new:(_,new)}=>names.extend(old.symmetric_difference(new).cloned()),
        DiffItem::Add(_,members)|DiffItem::Remove(_,members)=>names.extend(members.iter().cloned()),
    }}names
}
pub(crate) struct PrivateSelection<'a>{previous:&'a DeclarationInputs,current:&'a Arc<SharedLowerBindings>,initializers:&'a Globals,frames:Option<&'a super::invocation_directory::PrivateFrameRoster>,generated:Option<&'a crate::bootstrap::initializer_pipeline::InitializerReaders>,owner_global_equal:bool,chain_equal:std::cell::RefCell<HashMap<String,bool>>,chain_bytes:std::cell::Cell<usize>,_scratch:dm_output::retained_memory::AllocationReservation}
fn shared_fact_changed(old:&Arc<SharedLowerBindings>,current:&Arc<SharedLowerBindings>,fact:&F)->bool{
 let left=LowerBindings{shared:Some(Arc::clone(old)),..Default::default()}.try_binding_fact(fact);
 let right=LowerBindings{shared:Some(Arc::clone(current)),..Default::default()}.try_binding_fact(fact);
 match(left,right){(Ok(left),Ok(right))=>left!=right,_=>true}
}
fn initializer_presence_changed(old:&Globals,current:&Globals,name:&str)->bool{
 match(old.get(name),current.get(name)){(Ok(left),Ok(right))=>left.is_some()!=right.is_some(),_=>true}
}
impl PrivateSelection<'_>{
 fn receiver_equal(&self,key:&crate::ProcKey)->bool{
  let old_receiver=self.previous.private_frames.as_ref().and_then(|frames|frames.receiver(key)).or_else(||self.previous.generated.as_ref()?.get(key)?.receiver.as_deref());
  let Some(old_receiver)=old_receiver else{return false};
  let current_receiver=self.frames.and_then(|frames|frames.receiver(key)).or_else(||self.generated?.get(key)?.receiver.as_deref());
  let old=&self.previous.shared;let current=self.current;
  // Only this receiver mapping is consumed; unrelated modified types are separate inputs.
  if current_receiver!=Some(old_receiver)
      ||old.modified_instances.get(old_receiver)!=current.modified_instances.get(old_receiver)
      ||old.lazy_owners.error().is_some()||current.lazy_owners.error().is_some()
      ||old.lazy_declarations.error().is_some()||current.lazy_declarations.error().is_some(){return false;}
  if self.owner_global_equal{return true;}
  if let Some(equal)=self.chain_equal.borrow().get(old_receiver){return *equal;}
  let equal=(||{
   if old.lazy_owners.error().is_some()||current.lazy_owners.error().is_some()||old.modified_instances.contains_key(old_receiver)||current.modified_instances.contains_key(old_receiver){return false;}
   let (Some(a),Some(b))=(&old.lazy_owners.resolver,&current.lazy_owners.resolver)else{return false};
   match(a.field_chain_identity(old_receiver),b.field_chain_identity(old_receiver)){
    (Ok(Some(left)),Ok(Some(right)))=>left==right,
    // Unknown/legacy/failed source proofs select the conservative demand path.
    _=>false,
   }
  })();
  let charge=old_receiver.len()+96;let bytes=self.chain_bytes.get();if bytes.saturating_add(charge)<=8*1024*1024{self.chain_equal.borrow_mut().insert(old_receiver.to_owned(),equal);self.chain_bytes.set(bytes+charge);}equal
 }
 fn field_candidates(&self,max_bytes:usize,readers:Option<&BTreeSet<crate::ProcKey>>)->Option<BTreeSet<crate::ProcKey>>{
  let old=&self.previous.shared;let current=self.current;
  if old.fields!=current.fields||old.field_types!=current.field_types{return None;}
  let current_frames=self.frames?;let current_generated=self.generated?;
  let mut changed=BTreeSet::new();let mut bytes=std::mem::size_of::<BTreeSet<crate::ProcKey>>();
  if bytes>max_bytes{return None;}
  // Both source producers must be complete before a missing current reader
  // means removal. New procedures without prior graph edges validate on demand.
  let _=current_frames.keys()?;let _=current_generated.keys()?;
  for key in readers? {
   if current_frames.receipt(key).is_none()&&current_generated.get(key).is_none(){continue;}
   let same=self.previous.private_frames.as_ref().and_then(|frames|frames.receipt(key)).is_some_and(|receipt|Some(receipt)==current_frames.receipt(key));
   let generated_same=self.previous.generated.as_ref().and_then(|rows|rows.get(key)).is_some_and(|reader|current_generated.get(key).is_some_and(|next|reader.identity==next.identity));
   if (!same&&!generated_same)||!self.receiver_equal(key){
    if !changed.contains(key){let owned=key.clone();let charge=owned.path.capacity()+128;bytes=bytes.saturating_add(charge);if bytes>max_bytes||changed.len()>=128000{return None;}changed.insert(owned);}
   }
  }Some(changed)
 }
 pub(crate) fn select(&self,key:&crate::ProcKey,fact:&F)->bool{
  let same=match (&self.previous.private_frames,self.frames){(Some(old),Some(new))=>old.receipt(key).is_some_and(|receipt|Some(receipt)==new.receipt(key)),_=>false};
  let generated_same=match (&self.previous.generated,self.generated){(Some(old),Some(new))=>old.get(key).is_some_and(|reader|new.get(key).is_some_and(|next|reader.identity==next.identity)),_=>false};
  if !same&&!generated_same{return true;}let old=&self.previous.shared;let current=self.current;
  match fact{
   F::Field(name)=>old.fields.contains(name)!=current.fields.contains(name)||!self.receiver_equal(key),
   F::FieldType(name)=>old.field_types.get(name)!=current.field_types.get(name)||!self.receiver_equal(key),
   F::Global(name)=>shared_fact_changed(old,current,fact)||initializer_presence_changed(&self.previous.initializer_names,self.initializers,name),
   F::GlobalProc(_)=>shared_fact_changed(old,current,fact),
   F::GlobalType(_)=>shared_fact_changed(old,current,fact),_=>true,
  }
 }
}
// Owner-qualified facts consume only these actual source domains. Global
// fallback and unique-global ambiguity are distinct recorded facts and never
// inherit this exclusion capability.
fn member_source_controls_equal(old:&SharedLowerBindings,current:&SharedLowerBindings)->bool {
    old.parent_types.is_empty()&&current.parent_types.is_empty()
        &&old.lazy_owners.error().is_none()&&current.lazy_owners.error().is_none()
        &&old.lazy_declarations.error().is_none()&&current.lazy_declarations.error().is_none()
        &&old.member_types.is_empty()&&current.member_types.is_empty()
        &&old.member_globals.is_empty()&&current.member_globals.is_empty()
        &&old.member_procs.is_empty()&&current.member_procs.is_empty()
        &&old.known_member_fields.is_empty()&&current.known_member_fields.is_empty()
        &&old.known_member_procs.is_empty()&&current.known_member_procs.is_empty()
        &&old.member_proc_return_types.is_empty()&&current.member_proc_return_types.is_empty()
}
fn member_source_unchanged(
    old:&SharedLowerBindings,current:&SharedLowerBindings,fact:&F,
    chains:&mut HashMap<String,bool>,bytes:&mut usize,
)->bool {
    let owner=match fact {
        F::MemberType(owner,_)|F::MemberGlobal(owner,_)|F::MemberProc(owner,_)
        |F::DeclaredMemberProc(owner,_)|F::MemberProcReturnType(owner,_)
        |F::ParentProcReturnType(owner,_)=>owner.as_str(),
        _=>return false,
    };
    member_owner_source_unchanged(old,current,owner,chains,bytes)
}
fn member_owner_source_unchanged(old:&SharedLowerBindings,current:&SharedLowerBindings,owner:&str,chains:&mut HashMap<String,bool>,bytes:&mut usize)->bool {
    if !member_source_controls_equal(old,current)
        ||old.modified_instances.get(owner)!=current.modified_instances.get(owner) {return false;}
    let path=old.modified_instances.get(owner).map(String::as_str).unwrap_or(owner);
    if let Some(same)=chains.get(path) {return *same;}
    let same=match (&old.lazy_owners.resolver,&current.lazy_owners.resolver) {
        (Some(a),Some(b))=>match(a.semantic_chain_identity(path),b.semantic_chain_identity(path)) {
            (Ok(Some(a)),Ok(Some(b)))=>a==b,
            (left,right)=>{
                if let Err(error)=left {old.lazy_owners.record_error(error);}
                if let Err(error)=right {current.lazy_owners.record_error(error);}
                false
            },
        },_=>false,
    };
    let charge=path.len().saturating_add(256);
    if bytes.saturating_add(charge)<=8*1024*1024-40*1024 {
        chains.insert(path.to_owned(),same);*bytes+=charge;
    }
    same&&old.lazy_owners.error().is_none()&&current.lazy_owners.error().is_none()
}
impl DeclarationInputs {
    /// Only actual recorded owner-qualified facts can use the accepted source
    /// chain; independently recorded fallback/oracle facts retain their gates.
    pub(crate) fn member_source_selector<'a>(&'a self,current:&'a Arc<SharedLowerBindings>)->impl FnMut(&F)->bool+'a {
        let mut chains=HashMap::new();let mut bytes=0usize;
        let scratch=Arc::new(dm_output::retained_memory::AllocationAccount::default()).reserve(8*1024*1024);
        move|fact|{let _lease=&scratch;!member_source_unchanged(&self.shared,current,fact,&mut chains,&mut bytes)}
    }

    /// The graph's sole fact-intern producer groups exactly the six shared
    /// owner-qualified roles. Name/kind are not inputs to this source proof.
    pub(crate) fn member_owner_source_selector<'a>(&'a self,current:&'a Arc<SharedLowerBindings>)->impl FnMut(&str)->bool+'a {
        let mut chains=HashMap::new();let mut bytes=0usize;
        let scratch=Arc::new(dm_output::retained_memory::AllocationAccount::default()).reserve(8*1024*1024);
        move|owner|{let _lease=&scratch;!member_owner_source_unchanged(&self.shared,current,owner,&mut chains,&mut bytes)}
    }

    /// Candidate frontier comes only from complete authenticated producers.
    /// Private-frame changes add their actual recorded readers to the candidate
    /// frontier. Unknown receipts retain all roles, preserving lexical shadowing.
    pub(crate) fn frontier(&self,current:&Arc<SharedLowerBindings>,initializers:&Globals,current_frames:Option<&super::invocation_directory::PrivateFrameRoster>,generated:Option<&crate::bootstrap::initializer_pipeline::InitializerReaders>,field_readers:Option<&BTreeSet<crate::ProcKey>>)->crate::project_graph::BindingChangeFrontier{
        let mut frontier=crate::project_graph::BindingChangeFrontier::default();
        let old=&self.shared;
        let owner_equal=match(&old.lazy_owners.resolver,&current.lazy_owners.resolver){
            (Some(left),Some(right))=>left.identity()==right.identity()&&old.lazy_owners.error().is_none()&&current.lazy_owners.error().is_none(),_=>false
        };
        // These fields cover all non-global facts exposed by SharedLowerBindings.
        // Missing owner authority keeps the complete other-role frontier.
        frontier.other=!(owner_equal&&old.modified_instances==current.modified_instances
            &&old.member_global_oracle==current.member_global_oracle&&old.parent_types==current.parent_types
            &&old.member_types.is_empty()&&current.member_types.is_empty()
            &&old.member_globals.is_empty()&&current.member_globals.is_empty()
            &&old.known_member_fields.is_empty()&&current.known_member_fields.is_empty()
            &&old.member_procs.is_empty()&&current.member_procs.is_empty()
            &&old.known_member_procs.is_empty()&&current.known_member_procs.is_empty()
            &&old.member_proc_return_types.is_empty()&&current.member_proc_return_types.is_empty()
            &&old.fields==current.fields&&old.field_types==current.field_types
            &&old.global_proc_return_types==current.global_proc_return_types
            &&old.numeric_constants==current.numeric_constants&&old.string_constants==current.string_constants);
        let changed_frames=match(self.private_frames.as_ref(),current_frames){(Some(previous),Some(current))=>current.changed_keys(previous),_=>None};
        let changed_generated=match(self.generated.as_ref(),generated){(Some(previous),Some(current))=>current.changed_keys(previous),_=>None};
        let changed_readers=match(changed_frames,changed_generated){
            (Some(mut changed),Some(generated))=>{
                let mut charge=std::mem::size_of::<BTreeSet<crate::ProcKey>>()+changed.iter().map(|key|key.path.capacity()+128).sum::<usize>();
                let mut valid=charge<=8*1024*1024&&changed.len()<=128000;
                for key in generated{if !changed.contains(&key){charge=charge.saturating_add(key.path.capacity()+128);if charge>8*1024*1024||changed.len()>=128000{valid=false;break;}changed.insert(key);}}
                if valid{Some(changed)}else{None}
            },_=>None
        };
        if changed_readers.is_none()||old.lazy_declarations.error().is_some()||current.lazy_declarations.error().is_some(){frontier.other=true;return frontier;}
        frontier.private_readers=changed_readers;
        // Field readers are scoped separately from shared Member* and constant
        // facts. Their actual source keys and receiver facets license only this
        // private role; all other owner-related facts retain their broad gate.
        let private_bytes=frontier.private_readers.as_ref().map_or(0,|keys|std::mem::size_of_val(keys)+keys.iter().map(|key|key.path.capacity()+128).sum::<usize>());
        frontier.field_readers=self.private_selection(current,initializers,current_frames,generated).field_candidates((8*1024*1024usize).saturating_sub(private_bytes),field_readers);
        if let(Some((old_globals,old_types)),Some((new_globals,new_types)))=(old.lazy_declarations.maps(),current.lazy_declarations.maps()){
            frontier.globals=match(new_globals.changed_producer_partitions(old_globals).ok(),initializers.producer().changed_producer_partitions(self.initializer_names.producer()).ok()){
                (Some(left),Some(right))=>Some(std::array::from_fn(|index|left[index]|right[index])),_=>None
            };
            frontier.global_types=new_types.changed_producer_partitions(old_types).ok();
        }
        if let(Some(old_procs),Some(new_procs))=(old.lazy_declarations.procedures(),current.lazy_declarations.procedures()){frontier.global_procs=new_procs.changed_producer_partitions(old_procs).ok();}
        frontier
    }

    /// The production lazy owner resolver selects observed facts directly and
    /// never consumes legacy eager invocation overlays.
    pub(crate) fn requires_overlay_inventory(&self,current:&Arc<SharedLowerBindings>)->bool{self.shared.lazy_owners.resolver.is_none()&&current.lazy_owners.resolver.is_none()}
    pub(crate) fn snapshot(revision:&str,shared:Arc<SharedLowerBindings>,keys:&[crate::ProcKey],overlays:&[Arc<InvocationOverlay>],initializers:&Globals,private_frames_identity:Option<[u8;32]>,private_frames:Option<super::invocation_directory::PrivateFrameRoster>,generated:Option<crate::bootstrap::initializer_pipeline::InitializerReaders>)->Self {
        Self {revision:revision.to_owned(),private_frames_identity,private_frames,generated,shared,overlays:keys.iter().cloned().zip(overlays.iter().cloned()).collect(),initializer_names:initializers.clone()}
    }
    pub(crate) fn changes<'a>(&self,revision:&str,current:&Arc<SharedLowerBindings>,keys:&[crate::ProcKey],overlays:&[Arc<InvocationOverlay>],initializers:&Globals,private_frames_identity:Option<[u8;32]>,observed:impl Iterator<Item=&'a F>)->BTreeSet<F> {
        if self.revision==revision {return BTreeSet::new();}
        let old=&self.shared;
        if old.lazy_owners.resolver.is_some()||current.lazy_owners.resolver.is_some()||old.lazy_declarations.identity().is_some()||current.lazy_declarations.identity().is_some(){
            let old_frame=LowerBindings{shared:Some(Arc::clone(old)),..Default::default()};
            let current_frame=LowerBindings{shared:Some(Arc::clone(current)),..Default::default()};
            // Replay the actual graph readset through the authoritative owner
            // resolver, never infer absence from unloaded eager compatibility maps.
            let frames_unchanged=self.private_frames_identity.is_some()&&self.private_frames_identity==private_frames_identity;
            let owners_unchanged=match (&old.lazy_owners.resolver,&current.lazy_owners.resolver) {
                (Some(a),Some(b))=>a.identity()==b.identity()&&old.lazy_owners.error().is_none()&&current.lazy_owners.error().is_none()
                    &&old.modified_instances==current.modified_instances&&old.parent_types==current.parent_types,
                _=>false,
            };
            // These are exact producer receipts, not body/shape hints. Missing
            // legacy receipts or changed private inputs retain conservative role
            // refresh. Graph still refreshes every reader of a selected name;
            // per-instance narrowing requires keyed reverse-reader admission.
            // Only complete source-owned semantic chains license omission of
            // actual Member* replay. Inclusive owner chains also cover the
            // starting owner's parent selection for ParentProcReturnType.
            let mut member_chains=HashMap::<String,bool>::new();let mut member_chain_bytes=0usize;
            let _member_chain_scratch=Arc::new(dm_output::retained_memory::AllocationAccount::default()).reserve(8*1024*1024);
            return observed.filter(|fact|{
                if member_source_unchanged(old,current,fact,&mut member_chains,&mut member_chain_bytes){return false;}
                if !fact.is_shared(){return match fact {
                    F::Field(name)=>!frames_unchanged||!owners_unchanged||old.fields.contains(name)!=current.fields.contains(name),
                    F::FieldType(name)=>!frames_unchanged||!owners_unchanged||old.field_types.get(name)!=current.field_types.get(name),
                    F::Global(name)=>!frames_unchanged||shared_fact_changed(old,current,fact)||initializer_presence_changed(&self.initializer_names,initializers,name),
                    F::GlobalProc(_)=>!frames_unchanged||shared_fact_changed(old,current,fact),
                    F::GlobalType(_)=>!frames_unchanged||shared_fact_changed(old,current,fact),
                    _=>true,
                };}
                let old=old_frame.binding_fact(fact);let new=current_frame.binding_fact(fact);
                matches!(old,dm_codegen_byond::FactValue::Unavailable(_))||matches!(new,dm_codegen_byond::FactValue::Unavailable(_))||old!=new
            }).cloned().collect();
        }
        let mut fields=changed_set(&old.fields,&current.fields);
        fields.extend(changed_inventories(&old.known_member_fields,&current.known_member_fields));
        let mut field_types=changed_map(&old.field_types,&current.field_types);
        let member_types=changed_members(&old.member_types,&current.member_types);field_types.extend(member_types.iter().cloned());
        let member_globals=changed_members(&old.member_globals,&current.member_globals);
        let member_procs=changed_members(&old.member_procs,&current.member_procs);
        let declared_procs=changed_inventories(&old.known_member_procs,&current.known_member_procs);
        let return_types=changed_members(&old.member_proc_return_types,&current.member_proc_return_types);
        let mut globals=changed_set(&old.globals,&current.globals);
        // Legacy eager shared namespaces still select initializer presence via
        // actual observed names, rather than expanding either producer inventory.
        let initializer_changes=|name:&str|initializer_presence_changed(&self.initializer_names,initializers,name);
        let mut global_types=changed_map(&old.global_types,&current.global_types);
        let mut global_procs=changed_set(&old.global_procs,&current.global_procs);
        let edges=changed_persistent_map(&old.parent_types,&current.parent_types);
        let aliases=changed_map(&old.modified_instances,&current.modified_instances);
        let mut ancestry_field_change=false;
        for (key,overlay) in keys.iter().zip(overlays) {
            let Some(previous)=self.overlays.get(key) else {continue;};
            if previous.as_ref()==overlay.as_ref() {continue;}
            fields.extend(previous.fields.iter().chain(overlay.fields.iter()).cloned());
            fields.extend(previous.hidden_owner_fields.iter().chain(overlay.hidden_owner_fields.iter()).cloned());
            field_types.extend(previous.field_types.iter().chain(overlay.field_types.iter()).map(|(name,_)|name.clone()));
            globals.extend(previous.globals.iter().chain(overlay.globals.iter()).cloned());
            global_types.extend(previous.global_types.iter().chain(overlay.global_types.iter()).map(|(name,_)|name.clone()));
            global_procs.extend(previous.global_procs.iter().chain(overlay.global_procs.iter()).cloned());
            ancestry_field_change|=previous.current_type_path!=overlay.current_type_path;
        }
        let affected_owner=|owner:&str| {
            if aliases.contains(owner) {return true;}
            for shared in [old.as_ref(),current.as_ref()] {
                let mut owner=shared.modified_instances.get(owner).map(String::as_str).unwrap_or(owner);
                for _ in 0..64 {
                    if edges.contains(owner) {return true;}
                    let Some(parent)=shared.parent_types.get(owner) else {break};owner=parent;
                }
            }
            false
        };
        let old_frame=LowerBindings {shared:Some(Arc::clone(old)),prepared_member_globals:PreparedMemberGlobals::new(Arc::clone(old)),..Default::default()};
        let new_frame=LowerBindings {shared:Some(Arc::clone(current)),prepared_member_globals:PreparedMemberGlobals::new(Arc::clone(current)),..Default::default()};
        observed.filter(|fact|match fact {
            F::Field(name)=>fields.contains(name)||ancestry_field_change||!edges.is_empty(),
            F::FieldType(name)=>field_types.contains(name)||ancestry_field_change||!edges.is_empty(),
            F::Global(name)=>globals.contains(name)||initializer_changes(name),F::GlobalType(name)=>global_types.contains(name),F::GlobalProc(name)=>global_procs.contains(name),
            F::MemberType(owner,name)=>member_types.contains(name)||affected_owner(owner),
            F::MemberGlobal(owner,name)=>member_globals.contains(name)||affected_owner(owner),
            F::UniqueMemberGlobal(name)=>member_globals.contains(name)||fields.contains(name)||!edges.is_empty(),
            F::MemberProc(owner,name)=>member_procs.contains(name)||affected_owner(owner),
            F::DeclaredMemberProc(owner,name)=>declared_procs.contains(name)||affected_owner(owner),
            F::MemberProcReturnType(owner,name)|F::ParentProcReturnType(owner,name)=>return_types.contains(name)||affected_owner(owner),
            F::GlobalProcReturnType(name)=>old.global_proc_return_types.get(name)!=current.global_proc_return_types.get(name),
            F::NumericConstant(name)=>old.numeric_constants.get(name)!=current.numeric_constants.get(name),
            F::StringConstant(name)=>old.string_constants.get(name)!=current.string_constants.get(name),
            F::ModifiedInstance(name)=>aliases.contains(name),F::SharedPresence=>false,
        }).filter(|fact|!fact.is_shared()||old_frame.binding_fact(fact)!=new_frame.binding_fact(fact)).cloned().collect()
    }
    pub(crate) fn private_selection<'a>(&'a self,current:&'a Arc<SharedLowerBindings>,initializers:&'a Globals,frames:Option<&'a super::invocation_directory::PrivateFrameRoster>,generated:Option<&'a crate::bootstrap::initializer_pipeline::InitializerReaders>)->PrivateSelection<'a>{
        let old=&self.shared;
        let owner_global_equal=match (&old.lazy_owners.resolver,&current.lazy_owners.resolver){(Some(a),Some(b))=>a.identity()==b.identity()&&old.lazy_owners.error().is_none()&&current.lazy_owners.error().is_none()&&old.parent_types==current.parent_types,_=>false};
        PrivateSelection{previous:self,current,initializers,frames,generated,owner_global_equal,chain_equal:Default::default(),chain_bytes:Default::default(),_scratch:Arc::new(dm_output::retained_memory::AllocationAccount::default()).reserve(8*1024*1024+2*1024*1024)}
    }
    pub(crate) fn has_revision(&self,revision:&str)->bool {self.revision==revision}
    pub(crate) fn resident_bytes(&self)->usize {
        // Shared payloads remain one allocation even when the physical snapshot
        // has been evicted; only this compact pointer/key index is duplicated.
        self.generated.as_ref().map_or(0,|roster|roster.resident_bytes())+self.private_frames.as_ref().map_or(0,|roster|roster.resident_bytes())+self.revision.capacity()+self.overlays.iter().map(|(key,_)|key.path.capacity()+96).sum::<usize>()
            +self.initializer_names.resident_bytes()
    }
}
