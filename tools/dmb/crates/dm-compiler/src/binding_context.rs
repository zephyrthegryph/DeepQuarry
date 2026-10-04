//! Exact restart proof for binding evaluation, independent of procedure bodies.
//! This conservative producer covers every current binding input. Owner query
//! roots can replace the image digest once their production migration finishes.
use super::{ProcedureIds,Globals,ClassPaths, canonical::InvocationPlan, initializer_pipeline::InitializerRecipe};
use dm_output::wire_image::WireImageBuilder;
use dm_codegen_byond::SharedLowerBindings;
use serde::{Serialize, Serializer, ser::{SerializeSeq, SerializeStruct}};
use sha2::{Digest, Sha256};
use std::{collections::{BTreeMap, HashMap}, io, sync::{Arc,Mutex}};

struct OrderedShared<'a>(&'a SharedLowerBindings);
impl Serialize for OrderedShared<'_> {
    fn serialize<S:Serializer>(&self, serializer:S)->Result<S::Ok,S::Error> {
        let value=self.0;let mut fields=serializer.serialize_struct("BindingNamespace",20)?;
        macro_rules! direct {($field:ident)=>{fields.serialize_field(stringify!($field),&value.$field)?;}}
        macro_rules! sorted {($field:ident)=>{fields.serialize_field(stringify!($field),&value.$field.iter().collect::<BTreeMap<_,_>>())?;}}
        sorted!(modified_instances);sorted!(member_type_fingerprints);
        direct!(member_types);direct!(member_globals);direct!(known_member_fields);
        direct!(member_procs);direct!(known_member_procs);sorted!(global_proc_return_types);
        direct!(member_proc_return_types);direct!(parent_types);direct!(fields);direct!(globals);
        sorted!(field_types);sorted!(global_types);direct!(global_procs);
        sorted!(numeric_constants);sorted!(string_constants);direct!(fingerprint);
        // Explicit schema marker also prevents a future field addition being
        // confused with this complete current input model.
        fields.serialize_field("lazy_declarations",&value.lazy_declarations.identity())?;
        fields.serialize_field("version",&2u32)?;fields.end()
    }
}
struct OrderedInvocations<'a>(&'a [InvocationPlan]);
impl Serialize for OrderedInvocations<'_> {
    fn serialize<S:Serializer>(&self,serializer:S)->Result<S::Ok,S::Error> {
        let mut rows=serializer.serialize_seq(Some(self.0.len()))?;
        for plan in self.0 {
            rows.serialize_element(&(&plan.path,&plan.declaration_identity,&plan.inherited_identity,&plan.frame_digest,&plan.metadata,&plan.receiver,&plan.helpers,plan.static_count,plan.static_ids.iter().collect::<BTreeMap<_,_>>()))?;
        }rows.end()
    }
}
fn image_identity(image:&WireImageBuilder)->Option<[u8;32]> {
    if let Some(identity)=image.binding_source_identity().ok()?{
        let mut hash=Sha256::new();hash.update(b"complete-binding-source-proof-v1\0");hash.update(identity);
        return Some(hash.finalize().into());
    }
    let state=Arc::new(Mutex::new((Sha256::new(),0usize)));
    let sink=state.clone();
    image.encode_prefix_to_sink(Box::new(move |page| {
        let mut state=sink.lock().map_err(|_|io::Error::other("binding proof sink poisoned"))?;
        state.1=state.1.checked_add(page.len()).ok_or_else(||io::Error::other("binding proof size overflow"))?;
        if state.1>64*1024*1024 {return Err(io::Error::other("binding proof image exceeds 64 MiB"));}
        state.0.update(page);Ok(())
    })).ok()?;
    let digest=state.lock().ok()?.0.clone().finalize().into();Some(digest)
}
pub(crate) fn prepare(
    image:&WireImageBuilder,shared:&SharedLowerBindings,invocations:&[InvocationPlan],
    initializer_globals:&Globals,global_proc_ids:&ProcedureIds,
    class_paths:&ClassPaths,initializers:&[InitializerRecipe],modified:&[InitializerRecipe],
)->Option<crate::project_graph::BindingContextProof> {
    let image=image_identity(image)?;
    // Complete producer roots plus sparse current overlays authenticate negative
    // membership too. Carry the proof rather than decoding all three maps.
    let classes=class_paths.producer().producer_identity().ok()?;
    let globals=initializer_globals.producer().producer_identity().ok()?;
    let procedures=global_proc_ids.producer().producer_identity().ok()?;
    crate::project_graph::BindingContextProof::from_components(&(
        "complete-physical-binding-context-v5",env!("DM_EMISSION_FINGERPRINT"),image,
        OrderedShared(shared),OrderedInvocations(invocations),
        globals,
        procedures,classes,
        initializers,modified,
    )).ok()
}

/// Authenticate the complete immutable declaration graph once, then only its
/// exact post-prefix changes. The manifest digest is an encoding certificate:
/// all referenced fragments are checksum-validated on restoration. Harmless
/// representation changes may invalidate this certificate conservatively.
pub(crate) fn prepare_frozen(
    image:&WireImageBuilder,frozen:&super::canonical::FrozenSkeleton,
    builtin_vars:Option<u32>,
)->Option<crate::project_graph::BindingContextProof> {
    let state=&frozen.metadata;
    if let Some(identity)=frozen.binding_artifact_identity.get() {
        if let Some(delta)=image.append_only_context_delta_from(&frozen.image).ok()? {
            if std::env::var_os("DM_BUILD_TRACE").is_some() {eprintln!("DM_BUILD_TRACE binding context certificate: mode=append manifest={}",crate::content_hash::text(*identity));}
            return crate::project_graph::BindingContextProof::from_components(&(
                "authenticated-declaration-context-v3",env!("DM_EMISSION_FINGERPRINT"),
                identity,delta,builtin_vars,
            )).ok();
        }
        // A non-append mutation requires the complete current image certificate.
        if std::env::var_os("DM_BUILD_TRACE").is_some() {eprintln!("DM_BUILD_TRACE binding context certificate: mode=full manifest={}",crate::content_hash::text(*identity));}
        return crate::project_graph::BindingContextProof::from_components(&(
            "authenticated-declaration-context-full-v3",env!("DM_EMISSION_FINGERPRINT"),
            identity,image_identity(image)?,builtin_vars,
        )).ok();
    }
    prepare(image,&state.shared,&state.invocations,&state.initializer_globals,
        &state.global_proc_ids,&state.class_paths,&state.initializers,&state.modified_initializers)
}
