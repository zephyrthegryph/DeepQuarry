//! Contract between the MIR executor and project-specific generated ECS storage.

use crate::{DmIdentity, DmList, DmOutputTarget, DmValue, EcsVmError, constant_value, dm_string};
use bevy_ecs::prelude::*;
use parking_lot::RwLock as FastRwLock;
use rustydream_external_natives::{ExternalNativeError, ExternalNativeHost};
use rustydream_ir::Program;
use rustydream_native_core::{ResolvedTypeQuery, TypeQuery};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{BuildHasherDefault, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::{Arc, RwLock};

#[derive(Clone, Debug, PartialEq)]
pub struct DmOutputEvent {
    pub target: DmOutputTarget,
    pub value: DmValue,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DmVerbInfo {
    pub procedure: u32,
    pub name: String,
    pub description: String,
    pub category: String,
    pub argument_count: usize,
    pub argument_types: Vec<u32>,
    pub attributes: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DmExternalCallEvent {
    pub library: String,
    pub symbol: String,
    pub arguments: Vec<DmValue>,
    pub used_fallback: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DmUiEvent {
    Prompt {
        prompt_id: u32,
        recipient: DmValue,
        type_mask: u32,
        title: String,
        message: String,
        default_value: DmValue,
        choices: Option<DmList>,
    },
    Browse {
        recipient: DmValue,
        body: DmValue,
        options: String,
    },
    BrowseResource {
        recipient: DmValue,
        resource: DmValue,
        filename: Option<String>,
    },
    OutputControl {
        recipient: DmValue,
        message: DmValue,
        control: String,
    },
    Winset {
        recipient: DmValue,
        control: String,
        parameters: String,
    },
    InterfaceQuery {
        recipient: DmValue,
        control: String,
    },
}

pub type BevyExternalNative = dyn Fn(&dyn GeneratedRuntime, &mut World, &[DmValue]) -> Result<DmValue, EcsVmError>
    + Send
    + Sync
    + 'static;

#[derive(Clone)]
struct RegisteredExternalNative {
    minimum_arguments: usize,
    maximum_arguments: usize,
    handler: Arc<BevyExternalNative>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SemanticField {
    Type,
    ParentType,
    Loc,
    Contents,
    ClientMob,
    Appearance,
    WorldLog,
}

/// Generated projects implement this interface with their concrete component
/// types. Field operations are deliberately routed through the generated
/// implementation: ordinary fields can be direct component mutations, while
/// semantic fields such as `loc` can preserve DM-visible invariants.
pub trait GeneratedRuntime: Send + Sync + 'static {
    /// Compiled DMF text used to seed controls which exist before DM code
    /// begins issuing browse/winset mutations.
    fn initial_interface(&self) -> Option<String> {
        None
    }

    /// Project sandbox shared by host services such as external natives and
    /// `/savefile`. Generated runtimes without filesystem access return none.
    fn sandbox_root(&self) -> Option<PathBuf> {
        None
    }

    fn resource_path(&self, _id: u32) -> Option<String> {
        None
    }

    fn initialize_globals(&self, _globals: &mut [DmValue]) -> Result<(), EcsVmError> {
        Ok(())
    }
    fn global_names(&self) -> Vec<(String, u32)> {
        Vec::new()
    }
    /// Resolve a `var/static` declared on a DM type to its compiler global
    /// slot. Static variables are not instance component fields.
    fn type_global_id(&self, _type_id: u32, _name: &str) -> Option<u32> {
        None
    }
    fn visible_field_names(&self, _type_id: u32) -> Vec<String> {
        Vec::new()
    }
    /// Effective verb procedures visible on an instance of `type_id`.
    fn type_verbs(&self, _type_id: u32) -> Vec<u32> {
        Vec::new()
    }
    fn verb_info(&self, _procedure: u32) -> Option<DmVerbInfo> {
        None
    }
    /// Insert every physical layer and its compiled defaults for `type_id`.
    fn initialize_entity(
        &self,
        world: &mut World,
        entity: Entity,
        type_id: u32,
    ) -> Result<(), EcsVmError>;

    /// Release runtime-owned sparse storage before an ECS identity is reused.
    fn remove_entity(&self, _entity: Entity) {}

    fn load_field(&self, world: &World, entity: Entity, name: &str) -> Result<DmValue, EcsVmError>;

    /// Resolve a runtime-private numeric field token. Metadata runtimes use
    /// this to keep compiler-known accesses out of their string maps.
    fn field_token(&self, _name: &str) -> Option<u32> {
        None
    }

    fn load_field_token(
        &self,
        _world: &World,
        _entity: Entity,
        token: u32,
    ) -> Result<DmValue, EcsVmError> {
        Err(EcsVmError::UnknownField(format!("token {token}")))
    }

    fn load_fields(
        &self,
        world: &World,
        entity: Entity,
        names: &[&str],
    ) -> Result<Vec<DmValue>, EcsVmError> {
        names
            .iter()
            .map(|name| self.load_field(world, entity, name))
            .collect()
    }

    /// Whether every named field still has its compiled type default on this
    /// entity. Runtimes which cannot prove that cheaply must return false.
    fn fields_are_default(&self, _world: &World, _entity: Entity, _names: &[&str]) -> bool {
        false
    }

    fn store_field(
        &self,
        world: &mut World,
        entity: Entity,
        name: &str,
        value: DmValue,
    ) -> Result<(), EcsVmError>;

    fn store_field_token(
        &self,
        _world: &mut World,
        _entity: Entity,
        token: u32,
        _value: DmValue,
    ) -> Result<(), EcsVmError> {
        Err(EcsVmError::UnknownField(format!("token {token}")))
    }

    fn is_subtype(&self, type_id: u32, expected: u32) -> bool;

    fn resolve_type_query(&self, query: &TypeQuery) -> ResolvedTypeQuery {
        match query {
            TypeQuery::Type(id) | TypeQuery::Object(id) => ResolvedTypeQuery::Type(*id),
            TypeQuery::Path(_) => ResolvedTypeQuery::Ignored,
        }
    }

    fn descendants_inclusive(&self, type_id: u32) -> Vec<u32> {
        vec![type_id]
    }

    fn type_path(&self, _type_id: u32) -> Option<String> {
        None
    }

    fn parent_type_id(&self, _type_id: u32) -> Option<u32> {
        None
    }

    fn initializer(&self, _type_id: u32) -> Option<u32> {
        None
    }

    /// Return the compiled `initial()` value for a field without observing an
    /// entity's current mutable storage.
    fn initial_field(&self, _type_id: u32, _name: &str) -> Option<DmValue> {
        None
    }
    fn procedure_field(&self, _procedure_id: u32, _name: &str) -> Option<DmValue> {
        None
    }
    fn mark_appearance_dirty(&self, _world: &mut World, _entity: Entity) {}
    fn output(
        &self,
        _world: &mut World,
        target: DmOutputTarget,
        value: DmValue,
    ) -> Result<(), EcsVmError> {
        let _ = (target, value);
        Ok(())
    }
    fn ui_event(&self, _world: &mut World, _event: DmUiEvent) -> Result<(), EcsVmError> {
        Ok(())
    }
    fn drain_output_events(&self) -> Vec<DmOutputEvent> {
        Vec::new()
    }
    fn drain_ui_events(&self) -> Vec<DmUiEvent> {
        Vec::new()
    }
    fn external_call(
        &self,
        _world: &mut World,
        library: &str,
        symbol: &str,
        _arguments: Vec<DmValue>,
    ) -> Result<DmValue, EcsVmError> {
        Err(EcsVmError::Unsupported(format!(
            "unregistered external call {library}:{symbol}"
        )))
    }

    fn resolve_parent_initializer(&self, _type_id: u32, _current_proc: u32) -> Option<u32> {
        None
    }

    /// `override_index == 0` is normal virtual dispatch; larger values walk
    /// parent overrides and are used to implement `..()`.
    fn resolve_proc(&self, type_id: u32, name: &str, override_index: usize) -> Option<u32> {
        let _ = (type_id, name, override_index);
        None
    }

    fn resolve_parent_proc(&self, type_id: u32, current_proc: u32, name: &str) -> Option<u32> {
        let _ = current_proc;
        self.resolve_proc(type_id, name, 1)
    }

    fn semantic_field(&self, type_id: u32, name: &str) -> Option<SemanticField> {
        let _ = type_id;
        match name {
            "type" => Some(SemanticField::Type),
            "parent_type" => Some(SemanticField::ParentType),
            "loc" => Some(SemanticField::Loc),
            "contents" => Some(SemanticField::Contents),
            "appearance" => Some(SemanticField::Appearance),
            _ => None,
        }
    }

    fn load_semantic_field(
        &self,
        world: &World,
        entity: Entity,
        field: SemanticField,
        name: &str,
    ) -> Result<DmValue, EcsVmError> {
        if matches!(field, SemanticField::Type | SemanticField::ParentType) {
            let type_id = entity_type(world, entity)?;
            return Ok(match field {
                SemanticField::Type => DmValue::Type(type_id),
                SemanticField::ParentType => self
                    .parent_type_id(type_id)
                    .map(DmValue::Type)
                    .unwrap_or(DmValue::Null),
                _ => unreachable!(),
            });
        }
        self.load_field(world, entity, name)
    }

    fn store_semantic_field(
        &self,
        world: &mut World,
        entity: Entity,
        field: SemanticField,
        name: &str,
        value: DmValue,
    ) -> Result<(), EcsVmError> {
        if matches!(field, SemanticField::Type | SemanticField::ParentType) {
            return Err(EcsVmError::Unsupported(
                "the built-in type and parent_type fields are read-only".into(),
            ));
        }
        self.store_field(world, entity, name, value)
    }

    /// Atomically replace generated type-layer components and apply defaults.
    /// Implementations must leave the old layout intact if this returns `Err`.
    fn transition_entity(
        &self,
        world: &mut World,
        entity: Entity,
        from: u32,
        to: u32,
    ) -> Result<(), EcsVmError>;
}

/// Metadata-backed storage for loading an arbitrary OpenDream JSON document.
///
/// Generated runtimes remain the optimized deployment path. This implementation
/// provides identical runtime boundaries without requiring a Rust compilation
/// step, which makes boot diagnostics and development builds deterministic.
#[derive(Clone)]
pub struct MetadataRuntime {
    types: Vec<Option<MetadataType>>,
    field_name_ids: HashMap<String, u32>,
    field_names: Vec<String>,
    field_owner_cache:
        Arc<FastRwLock<crate::inline_cache::InlineCache<(u32, u32), Option<u32>, 65536>>>,
    type_paths: BTreeMap<String, u32>,
    descendants: BTreeMap<u32, Vec<u32>>,
    globals: BTreeMap<u32, DmValue>,
    global_names: Vec<(String, u32)>,
    output_events: Arc<RwLock<Vec<DmOutputEvent>>>,
    ui_events: Arc<RwLock<Vec<DmUiEvent>>>,
    proc_paths: BTreeMap<String, Vec<u32>>,
    external_events: Arc<RwLock<Vec<DmExternalCallEvent>>>,
    capture_external_events: bool,
    external_host: Option<Arc<Mutex<ExternalNativeHost>>>,
    external_natives: BTreeMap<(String, String), RegisteredExternalNative>,
    missing_external_fallback: bool,
    resources: Vec<String>,
    procedures: BTreeMap<u32, MetadataProcedure>,
    interface: Option<String>,
}

#[derive(Clone, Debug)]
struct MetadataType {
    path: String,
    parent: Option<u32>,
    initializer: Option<u32>,
    declared: BTreeMap<u32, DmValue>,
    field_slots: Arc<NumericMap<usize>>,
    field_tokens: Arc<[u32]>,
    field_defaults: Arc<[DmValue]>,
    global_variables: BTreeMap<String, u32>,
    procedures: BTreeMap<String, Vec<u32>>,
    verbs: Vec<String>,
}

#[derive(Clone, Debug)]
struct MetadataProcedure {
    name: String,
    verb_name: Option<String>,
    category: Option<String>,
    description: Option<String>,
    invisibility: i8,
    source: Option<u32>,
    argument_count: usize,
    argument_types: Vec<u32>,
    attributes: u32,
}

#[derive(Default)]
struct U32IdentityHasher(u64);

impl Hasher for U32IdentityHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        // NumericMap is keyed exclusively by u32. Keep a deterministic
        // fallback for generic Hash machinery without paying SipHash's cost.
        self.0 = bytes.iter().fold(0xcbf29ce484222325, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
        });
    }

    fn write_u32(&mut self, value: u32) {
        self.0 = u64::from(value);
    }
}

type NumericMap<V> = HashMap<u32, V, BuildHasherDefault<U32IdentityHasher>>;

/// Metadata-world field storage lives on the entity it belongs to. This keeps
/// native field access on Bevy's direct component lookup path instead of
/// taking a process-wide lock and hashing the entity through a second table.
#[derive(Component, Clone, Debug)]
struct MetadataFieldSlots {
    type_id: u32,
    /// Fixed-slot pages allocated only when at least one field in the page
    /// differs from its inherited default. This preserves O(1) layout/slot
    /// addressing without copying a type's complete default vector for the
    /// common one- or two-field constructor override.
    values: Vec<Option<Box<[DmValue]>>>,
    override_count: usize,
}

const METADATA_FIELD_PAGE_SIZE: usize = 16;

impl MetadataRuntime {
    pub fn from_program(program: &Program) -> Result<Self, EcsVmError> {
        let definitions: BTreeMap<u32, _> = program
            .types
            .iter()
            .filter_map(|ty| ty.id.map(|id| (id, ty)))
            .collect();
        let field_names = program
            .types
            .iter()
            .flat_map(|ty| ty.variables.keys().cloned())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let field_name_ids = field_names
            .iter()
            .enumerate()
            .map(|(id, name)| (name.clone(), id as u32))
            .collect::<HashMap<_, _>>();
        let mut types = BTreeMap::new();
        for (&id, ty) in &definitions {
            let mut cursor = Some(id);
            let mut visited = BTreeSet::new();
            while let Some(type_id) = cursor {
                if !visited.insert(type_id) {
                    return Err(EcsVmError::Unsupported(format!(
                        "cyclic type ancestry at {type_id}"
                    )));
                }
                let definition = definitions
                    .get(&type_id)
                    .ok_or(EcsVmError::UnknownType(type_id))?;
                cursor = definition.parent_id;
            }

            // The ancestry walk above validates the hierarchy. Keep only this
            // type's declarations; inherited lookup is performed through the
            // parent chain instead of materializing millions of duplicate map
            // entries across the metadata fallback.
            let declared = ty
                .variables
                .iter()
                .map(|(name, value)| (field_name_ids[name], constant_value(value)))
                .collect();
            types.insert(
                id,
                MetadataType {
                    path: ty.path.clone(),
                    parent: ty.parent_id,
                    initializer: ty.init_procedure,
                    declared,
                    field_slots: Arc::new(NumericMap::default()),
                    field_tokens: Arc::from([]),
                    field_defaults: Arc::from([]),
                    global_variables: ty.global_variables.clone(),
                    procedures: ty.procedures.clone(),
                    verbs: ty.verbs.clone(),
                },
            );
        }
        fn populate_field_layout(
            id: u32,
            types: &mut BTreeMap<u32, MetadataType>,
            active: &mut BTreeSet<u32>,
        ) {
            if types.get(&id).is_some_and(|ty| !ty.field_tokens.is_empty()) {
                return;
            }
            assert!(active.insert(id), "metadata ancestry was already validated");
            let parent = types.get(&id).and_then(|ty| ty.parent);
            if let Some(parent) = parent {
                populate_field_layout(parent, types, active);
            }
            if types[&id].declared.is_empty()
                && let Some(parent) = parent
            {
                let inherited = (
                    types[&parent].field_tokens.clone(),
                    types[&parent].field_defaults.clone(),
                    types[&parent].field_slots.clone(),
                );
                let ty = types.get_mut(&id).expect("known metadata type");
                ty.field_tokens = inherited.0;
                ty.field_defaults = inherited.1;
                ty.field_slots = inherited.2;
                active.remove(&id);
                return;
            }
            let (mut tokens, mut defaults) = parent
                .and_then(|parent| types.get(&parent))
                .map(|ty| (ty.field_tokens.to_vec(), ty.field_defaults.to_vec()))
                .unwrap_or_default();
            for (&token, value) in &types[&id].declared {
                if let Some(slot) = tokens.iter().position(|candidate| *candidate == token) {
                    defaults[slot] = value.clone();
                } else {
                    tokens.push(token);
                    defaults.push(value.clone());
                }
            }
            let slots = tokens
                .iter()
                .enumerate()
                .map(|(slot, &token)| (token, slot))
                .collect();
            let ty = types.get_mut(&id).expect("known metadata type");
            ty.field_tokens = tokens.into();
            ty.field_defaults = defaults.into();
            ty.field_slots = Arc::new(slots);
            active.remove(&id);
        }
        for id in types.keys().copied().collect::<Vec<_>>() {
            populate_field_layout(id, &mut types, &mut BTreeSet::new());
        }
        let globals = program
            .globals
            .iter()
            .filter_map(|global| global.id.map(|id| (id, constant_value(&global.value))))
            .collect();
        let global_names = program
            .globals
            .iter()
            .filter_map(|global| global.id.map(|id| (global.name.clone(), id)))
            .collect();
        let mut proc_paths: BTreeMap<String, Vec<u32>> = BTreeMap::new();
        for procedure in &program.procedures {
            // OpenDream preserves DM's declaration spelling in attribute bit
            // 0x2: shorthand `/type/Foo()` methods carry the bit, while
            // explicit `/type/proc/Foo()` path declarations do not. Only the
            // latter are members of the `/type/proc` path queried by typesof().
            // Mixing both forms makes constructs such as CHOMP's global-vars
            // controller include and recursively invoke Initialize itself.
            if procedure.attributes & 0x2 != 0 {
                continue;
            }
            if let Some(type_id) = procedure.owning_type_id {
                if let Some(ty) = types.get(&type_id) {
                    proc_paths
                        .entry(format!("{}/proc", ty.path))
                        .or_default()
                        .push(procedure.id);
                }
            }
        }
        proc_paths.insert("/proc".into(), program.global_procedures.clone());
        let procedures = program
            .procedures
            .iter()
            .map(|procedure| {
                let verb = procedure.verb.as_ref();
                (
                    procedure.id,
                    MetadataProcedure {
                        name: procedure.name.clone(),
                        verb_name: verb.and_then(|verb| verb.name.clone()),
                        category: verb.and_then(|verb| verb.category.clone()),
                        description: verb.and_then(|verb| verb.description.clone()),
                        invisibility: verb.map_or(0, |verb| verb.invisibility),
                        source: verb.and_then(|verb| verb.source),
                        argument_count: procedure.parameters.len(),
                        argument_types: procedure
                            .parameter_metadata
                            .iter()
                            .map(|parameter| parameter.value_type)
                            .collect(),
                        attributes: procedure.attributes,
                    },
                )
            })
            .collect();
        let type_paths = types
            .iter()
            .map(|(&id, ty)| (ty.path.clone(), id))
            .collect();
        let mut descendants: BTreeMap<u32, Vec<u32>> =
            types.keys().map(|&id| (id, Vec::new())).collect();
        for &candidate in types.keys() {
            let mut cursor = Some(candidate);
            while let Some(type_id) = cursor {
                descendants
                    .get_mut(&type_id)
                    .expect("ancestor is a known metadata type")
                    .push(candidate);
                cursor = types.get(&type_id).and_then(|ty| ty.parent);
            }
        }
        let mut type_slots =
            vec![None; types.keys().next_back().copied().unwrap_or(0) as usize + 1];
        for (id, ty) in types {
            type_slots[id as usize] = Some(ty);
        }
        Ok(Self {
            types: type_slots,
            field_name_ids,
            field_names,
            field_owner_cache: Arc::new(FastRwLock::new(
                crate::inline_cache::InlineCache::default(),
            )),
            type_paths,
            descendants,
            globals,
            global_names,
            output_events: Arc::new(RwLock::new(Vec::new())),
            ui_events: Arc::new(RwLock::new(Vec::new())),
            proc_paths,
            external_events: Arc::new(RwLock::new(Vec::new())),
            capture_external_events: true,
            external_host: None,
            external_natives: BTreeMap::new(),
            missing_external_fallback: false,
            resources: program.resources.clone(),
            procedures,
            interface: program.interface.clone(),
        })
    }

    /// Enable the audited, in-process external-native registry, sandboxed to
    /// the supplied DM project root. Without this explicit configuration all
    /// external calls remain fail-closed.
    pub fn with_external_project_root(
        mut self,
        project_root: impl AsRef<Path>,
    ) -> Result<Self, EcsVmError> {
        let host = ExternalNativeHost::new(project_root).map_err(|error| {
            EcsVmError::Unsupported(format!("external-native configuration failed: {error}"))
        })?;
        self.external_host = Some(Arc::new(Mutex::new(host)));
        Ok(self)
    }

    /// Diagnostic-only mode for advancing compatibility probes past optional
    /// project DLLs that have not yet been ported. Production runtimes remain
    /// fail-closed unless this is explicitly enabled.
    pub fn with_missing_external_fallback(mut self) -> Self {
        self.missing_external_fallback = true;
        self
    }

    /// Register an in-process external symbol whose implementation operates
    /// directly on Bevy ECS state and typed DM values. This is the native path
    /// for project libraries such as Verdigris; it deliberately bypasses the
    /// string-only compatibility ABI used by rust_g DLL calls.
    pub fn with_bevy_external_native<F>(
        mut self,
        library: impl Into<String>,
        symbol: impl Into<String>,
        minimum_arguments: usize,
        maximum_arguments: usize,
        handler: F,
    ) -> Result<Self, EcsVmError>
    where
        F: Fn(&dyn GeneratedRuntime, &mut World, &[DmValue]) -> Result<DmValue, EcsVmError>
            + Send
            + Sync
            + 'static,
    {
        if minimum_arguments > maximum_arguments {
            return Err(EcsVmError::Unsupported(format!(
                "invalid external-native arity {minimum_arguments}..={maximum_arguments}"
            )));
        }
        let key = (library.into(), symbol.into());
        if self.external_natives.contains_key(&key) {
            return Err(EcsVmError::Unsupported(format!(
                "duplicate external-native registration {}:{}",
                key.0, key.1
            )));
        }
        self.external_natives.insert(
            key,
            RegisteredExternalNative {
                minimum_arguments,
                maximum_arguments,
                handler: Arc::new(handler),
            },
        );
        Ok(self)
    }

    pub fn output_events(&self) -> Vec<DmOutputEvent> {
        self.output_events
            .read()
            .expect("output event lock poisoned")
            .clone()
    }
    pub fn external_call_events(&self) -> Vec<DmExternalCallEvent> {
        self.external_events
            .read()
            .expect("external event lock poisoned")
            .clone()
    }

    /// Detailed external-call arguments are useful for conformance tests and
    /// diagnostics, but retaining them for every high-frequency native call
    /// is prohibitively expensive in a live world.
    pub fn with_external_event_capture(mut self, enabled: bool) -> Self {
        self.capture_external_events = enabled;
        self
    }
    pub fn ui_events(&self) -> Vec<DmUiEvent> {
        self.ui_events
            .read()
            .expect("UI event lock poisoned")
            .clone()
    }

    fn inherited_default_id(&self, mut type_id: u32, field: u32) -> Option<&DmValue> {
        let concrete = type_id;
        let types = &self.types;
        let owner = self.field_owner_cache.write().get_or_insert_with(
            1,
            (concrete, field),
            |(_, field)| loop {
                let Some(ty) = types.get(type_id as usize).and_then(Option::as_ref) else {
                    return None;
                };
                if ty.declared.contains_key(field) {
                    return Some(type_id);
                }
                let Some(parent) = ty.parent else {
                    return None;
                };
                type_id = parent;
            },
        )?;
        self.types
            .get(owner as usize)?
            .as_ref()?
            .declared
            .get(&field)
    }

    fn inherited_field_ids(&self, mut type_id: u32) -> BTreeSet<u32> {
        let mut names = BTreeSet::new();
        while let Some(ty) = self.types.get(type_id as usize).and_then(Option::as_ref) {
            names.extend(ty.declared.keys().copied());
            let Some(parent) = ty.parent else { break };
            type_id = parent;
        }
        names
    }

    fn field_layout(&self, type_id: u32, field: u32) -> Option<(usize, &DmValue)> {
        let ty = self.types.get(type_id as usize)?.as_ref()?;
        let slot = *ty.field_slots.get(&field)?;
        Some((slot, &ty.field_defaults[slot]))
    }

    fn field_slot_value(&self, fields: &MetadataFieldSlots, field: u32) -> Option<DmValue> {
        let (slot, default) = self.field_layout(fields.type_id, field)?;
        let page = slot / METADATA_FIELD_PAGE_SIZE;
        let offset = slot % METADATA_FIELD_PAGE_SIZE;
        Some(
            fields
                .values
                .get(page)
                .and_then(Option::as_ref)
                .map_or_else(|| default.clone(), |values| values[offset].clone()),
        )
    }

    fn store_field_slot(
        &self,
        fields: &mut MetadataFieldSlots,
        field: u32,
        value: DmValue,
    ) -> Result<(), EcsVmError> {
        let ty = self
            .types
            .get(fields.type_id as usize)
            .and_then(Option::as_ref)
            .ok_or(EcsVmError::UnknownType(fields.type_id))?;
        let slot = *ty
            .field_slots
            .get(&field)
            .ok_or_else(|| EcsVmError::UnknownField(format!("token {field}")))?;
        let default = &ty.field_defaults[slot];
        let page = slot / METADATA_FIELD_PAGE_SIZE;
        let offset = slot % METADATA_FIELD_PAGE_SIZE;
        if fields.values.get(page).and_then(Option::as_ref).is_none() && &value == default {
            return Ok(());
        }
        if fields.values.len() <= page {
            fields.values.resize_with(page + 1, || None);
        }
        let page_start = page * METADATA_FIELD_PAGE_SIZE;
        let page_end = (page_start + METADATA_FIELD_PAGE_SIZE).min(ty.field_defaults.len());
        let values = fields.values[page].get_or_insert_with(|| {
            ty.field_defaults[page_start..page_end]
                .to_vec()
                .into_boxed_slice()
        });
        let was_override = &values[offset] != default;
        let is_override = &value != default;
        values[offset] = value;
        fields.override_count = match (was_override, is_override) {
            (false, true) => fields.override_count + 1,
            (true, false) => fields.override_count - 1,
            _ => fields.override_count,
        };
        if !is_override
            && values
                .iter()
                .enumerate()
                .all(|(index, value)| value == &ty.field_defaults[page_start + index])
        {
            fields.values[page] = None;
            while fields.values.last().is_some_and(Option::is_none) {
                fields.values.pop();
            }
        }
        if fields.override_count == 0 {
            fields.values.clear();
        }
        Ok(())
    }
}

impl GeneratedRuntime for MetadataRuntime {
    fn initial_interface(&self) -> Option<String> {
        let interface = self.interface.as_ref()?;
        if interface.contains(['\n', '\r']) {
            return Some(interface.clone());
        }
        let root = self.sandbox_root()?.canonicalize().ok()?;
        let relative = interface.replace('\\', "/");
        let path = root.join(relative).canonicalize().ok()?;
        path.starts_with(&root)
            .then(|| std::fs::read_to_string(path).ok())
            .flatten()
    }

    fn sandbox_root(&self) -> Option<PathBuf> {
        self.external_host
            .as_ref()
            .map(|host| {
                host.lock()
                    .map(|host| host.project_root().to_owned())
                    .map_err(|_| ())
            })
            .and_then(Result::ok)
    }

    fn resource_path(&self, id: u32) -> Option<String> {
        self.resources.get(id as usize).cloned()
    }

    fn verb_info(&self, procedure_id: u32) -> Option<DmVerbInfo> {
        let procedure = self.procedures.get(&procedure_id)?;
        Some(DmVerbInfo {
            procedure: procedure_id,
            name: procedure
                .verb_name
                .clone()
                .unwrap_or_else(|| procedure.name.clone()),
            description: procedure.description.clone().unwrap_or_default(),
            category: procedure.category.clone().unwrap_or_default(),
            argument_count: procedure.argument_count,
            argument_types: procedure.argument_types.clone(),
            attributes: procedure.attributes,
        })
    }

    fn semantic_field(&self, type_id: u32, name: &str) -> Option<SemanticField> {
        if name == "log"
            && self
                .types
                .get(type_id as usize)
                .and_then(Option::as_ref)
                .is_some_and(|ty| ty.path == "/world")
        {
            return Some(SemanticField::WorldLog);
        }
        match name {
            "type" => Some(SemanticField::Type),
            "parent_type" => Some(SemanticField::ParentType),
            "loc" => Some(SemanticField::Loc),
            "contents" => Some(SemanticField::Contents),
            "appearance" => Some(SemanticField::Appearance),
            _ => None,
        }
    }
    fn output(
        &self,
        _world: &mut World,
        target: DmOutputTarget,
        value: DmValue,
    ) -> Result<(), EcsVmError> {
        self.output_events
            .write()
            .expect("output event lock poisoned")
            .push(DmOutputEvent { target, value });
        Ok(())
    }

    fn ui_event(&self, _world: &mut World, event: DmUiEvent) -> Result<(), EcsVmError> {
        self.ui_events
            .write()
            .expect("UI event lock poisoned")
            .push(event);
        Ok(())
    }
    fn drain_output_events(&self) -> Vec<DmOutputEvent> {
        std::mem::take(
            &mut *self
                .output_events
                .write()
                .expect("output event lock poisoned"),
        )
    }
    fn drain_ui_events(&self) -> Vec<DmUiEvent> {
        std::mem::take(&mut *self.ui_events.write().expect("UI event lock poisoned"))
    }
    fn external_call(
        &self,
        world: &mut World,
        library: &str,
        symbol: &str,
        arguments: Vec<DmValue>,
    ) -> Result<DmValue, EcsVmError> {
        if let Some(native) = self
            .external_natives
            .get(&(library.to_owned(), symbol.to_owned()))
        {
            if self.capture_external_events {
                self.external_events
                    .write()
                    .expect("external event lock poisoned")
                    .push(DmExternalCallEvent {
                        library: library.into(),
                        symbol: symbol.into(),
                        arguments: arguments.clone(),
                        used_fallback: false,
                    });
            }
            if !(native.minimum_arguments..=native.maximum_arguments).contains(&arguments.len()) {
                return Err(EcsVmError::Unsupported(format!(
                    "external native {library}:{symbol} expected {}..={} arguments, received {}",
                    native.minimum_arguments,
                    native.maximum_arguments,
                    arguments.len()
                )));
            }
            return (native.handler)(self, world, &arguments);
        }
        let configured = self.external_host.is_some();
        if library != "rust_g64" {
            let argument_count = arguments.len();
            if self.capture_external_events {
                self.external_events
                    .write()
                    .expect("external event lock poisoned")
                    .push(DmExternalCallEvent {
                        library: library.into(),
                        symbol: symbol.into(),
                        arguments,
                        used_fallback: self.missing_external_fallback,
                    });
            }
            if self.missing_external_fallback {
                if std::env::var_os("RUSTYDREAM_EXTERNAL_REPORT").is_some() {
                    eprintln!(
                        "EXTERNAL_FALLBACK library={library:?} symbol={symbol:?} arguments={}",
                        argument_count
                    );
                }
                return Ok(DmValue::Null);
            }
            return Err(EcsVmError::Unsupported(format!(
                "unregistered external library {library} for symbol {symbol}"
            )));
        }
        if self.capture_external_events {
            self.external_events
                .write()
                .expect("external event lock poisoned")
                .push(DmExternalCallEvent {
                    library: library.into(),
                    symbol: symbol.into(),
                    arguments: arguments.clone(),
                    used_fallback: false,
                });
        }
        let Some(host) = &self.external_host else {
            return Err(EcsVmError::Unsupported(format!(
                "external-native host is not configured for {library}:{symbol}"
            )));
        };
        debug_assert!(configured);
        let arguments: Vec<String> = arguments.iter().map(dm_string).collect();
        let result = host
            .lock()
            .map_err(|_| EcsVmError::Unsupported("external-native host lock poisoned".into()))?
            .call(symbol, &arguments);
        let result = match result {
            Ok(result) => result,
            Err(ExternalNativeError::UnsupportedSymbol(_)) if self.missing_external_fallback => {
                if let Some(event) = self
                    .external_events
                    .write()
                    .expect("external event lock poisoned")
                    .last_mut()
                {
                    event.used_fallback = true;
                }
                if std::env::var_os("RUSTYDREAM_EXTERNAL_REPORT").is_some() {
                    eprintln!(
                        "EXTERNAL_FALLBACK library={library:?} symbol={symbol:?} arguments={}",
                        arguments.len()
                    );
                }
                return Ok(DmValue::Null);
            }
            Err(error) => {
                return Err(EcsVmError::Unsupported(format!(
                    "external call {library}:{symbol} failed: {error}"
                )));
            }
        };
        Ok(DmValue::String(result))
    }
    fn load_semantic_field(
        &self,
        world: &World,
        entity: Entity,
        field: SemanticField,
        name: &str,
    ) -> Result<DmValue, EcsVmError> {
        match field {
            SemanticField::WorldLog => return Ok(DmValue::OutputTarget(DmOutputTarget::WorldLog)),
            SemanticField::Type => return Ok(DmValue::Type(entity_type(world, entity)?)),
            SemanticField::ParentType => {
                let type_id = entity_type(world, entity)?;
                return Ok(self
                    .parent_type_id(type_id)
                    .map(DmValue::Type)
                    .unwrap_or(DmValue::Null));
            }
            _ => {}
        }
        self.load_field(world, entity, name)
    }
    fn global_names(&self) -> Vec<(String, u32)> {
        self.global_names.clone()
    }
    fn type_global_id(&self, type_id: u32, name: &str) -> Option<u32> {
        let mut cursor = Some(type_id);
        while let Some(id) = cursor {
            let ty = self.types.get(id as usize)?.as_ref()?;
            if let Some(slot) = ty.global_variables.get(name) {
                return Some(*slot);
            }
            cursor = ty.parent;
        }
        None
    }
    fn visible_field_names(&self, type_id: u32) -> Vec<String> {
        let mut names = self
            .inherited_field_ids(type_id)
            .into_iter()
            .filter_map(|field| self.field_names.get(field as usize).cloned())
            .collect::<BTreeSet<_>>();
        // BYOND's datum.vars includes var/global declarations visible through
        // the instance's type path. The values remain backed by compiler
        // global slots; only their names participate in this live proxy.
        let mut cursor = Some(type_id);
        while let Some(id) = cursor {
            let Some(ty) = self.types.get(id as usize).and_then(Option::as_ref) else {
                break;
            };
            names.extend(ty.global_variables.keys().cloned());
            cursor = ty.parent;
        }
        let mut names: Vec<_> = names.into_iter().collect();
        if !names.iter().any(|name| name == "vars") {
            names.push("vars".into());
        }
        names.sort();
        names
    }
    fn type_verbs(&self, type_id: u32) -> Vec<u32> {
        let mut names = BTreeSet::new();
        let mut cursor = Some(type_id);
        while let Some(id) = cursor {
            let Some(ty) = self.types.get(id as usize).and_then(Option::as_ref) else {
                break;
            };
            names.extend(ty.verbs.iter().cloned());
            cursor = ty.parent;
        }
        names
            .into_iter()
            .filter_map(|name| self.resolve_proc(type_id, &name, 0))
            .collect()
    }
    fn initialize_globals(&self, globals: &mut [DmValue]) -> Result<(), EcsVmError> {
        for (&id, value) in &self.globals {
            let slot = globals
                .get_mut(id as usize)
                .ok_or(EcsVmError::InvalidGlobal(id))?;
            *slot = value.clone();
        }
        Ok(())
    }

    fn initial_field(&self, type_id: u32, name: &str) -> Option<DmValue> {
        self.field_name_ids
            .get(name)
            .and_then(|field| self.inherited_default_id(type_id, *field))
            .cloned()
    }

    fn procedure_field(&self, procedure_id: u32, name: &str) -> Option<DmValue> {
        let procedure = self.procedures.get(&procedure_id)?;
        Some(match name {
            "name" => DmValue::String(
                procedure
                    .verb_name
                    .clone()
                    .unwrap_or_else(|| procedure.name.clone()),
            ),
            "category" => procedure
                .category
                .clone()
                .map(DmValue::String)
                .unwrap_or(DmValue::Null),
            "desc" => procedure
                .description
                .clone()
                .map(DmValue::String)
                .unwrap_or(DmValue::Null),
            "invisibility" => DmValue::Number(procedure.invisibility as f64),
            "hidden" => DmValue::Number(f64::from(procedure.attributes & (1 << 3) != 0)),
            "popup_menu" => DmValue::Number(f64::from(procedure.attributes & (1 << 4) == 0)),
            "instant" => DmValue::Number(f64::from(procedure.attributes & (1 << 6) != 0)),
            "background" => DmValue::Number(f64::from(procedure.attributes & (1 << 7) != 0)),
            "waitfor" => DmValue::Number(f64::from(procedure.attributes & (1 << 5) == 0)),
            "src" => procedure
                .source
                .map(|source| DmValue::Number(source as f64))
                .unwrap_or(DmValue::Null),
            _ => return None,
        })
    }

    fn initialize_entity(
        &self,
        world: &mut World,
        entity: Entity,
        type_id: u32,
    ) -> Result<(), EcsVmError> {
        if self.types.get(type_id as usize).is_none_or(Option::is_none) {
            return Err(EcsVmError::UnknownType(type_id));
        }
        world
            .get_entity_mut(entity)
            .map_err(|_| EcsVmError::InvalidEntity(entity))?
            .insert(MetadataFieldSlots {
                type_id,
                values: Vec::new(),
                override_count: 0,
            });
        Ok(())
    }

    fn remove_entity(&self, _entity: Entity) {}

    fn load_field(&self, world: &World, entity: Entity, name: &str) -> Result<DmValue, EcsVmError> {
        let field = *self
            .field_name_ids
            .get(name)
            .ok_or_else(|| EcsVmError::UnknownField(name.into()))?;
        world
            .get::<MetadataFieldSlots>(entity)
            .and_then(|fields| self.field_slot_value(fields, field))
            .ok_or_else(|| EcsVmError::UnknownField(name.into()))
    }

    fn field_token(&self, name: &str) -> Option<u32> {
        self.field_name_ids.get(name).copied()
    }

    fn load_field_token(
        &self,
        world: &World,
        entity: Entity,
        field: u32,
    ) -> Result<DmValue, EcsVmError> {
        world
            .get::<MetadataFieldSlots>(entity)
            .and_then(|fields| self.field_slot_value(fields, field))
            .ok_or_else(|| EcsVmError::UnknownField(format!("token {field}")))
    }

    fn load_fields(
        &self,
        world: &World,
        entity: Entity,
        names: &[&str],
    ) -> Result<Vec<DmValue>, EcsVmError> {
        let entity_fields = world.get::<MetadataFieldSlots>(entity);
        names
            .iter()
            .map(|name| {
                let field = *self
                    .field_name_ids
                    .get(*name)
                    .ok_or_else(|| EcsVmError::UnknownField((*name).into()))?;
                entity_fields
                    .and_then(|fields| self.field_slot_value(fields, field))
                    .ok_or_else(|| EcsVmError::UnknownField((*name).into()))
            })
            .collect()
    }

    fn fields_are_default(&self, world: &World, entity: Entity, names: &[&str]) -> bool {
        if world.get_entity(entity).is_err() {
            return false;
        }
        let entity_fields = world.get::<MetadataFieldSlots>(entity);
        names.iter().all(|name| {
            self.field_name_ids.get(*name).is_none_or(|field| {
                entity_fields.is_some_and(|fields| {
                    self.field_layout(fields.type_id, *field)
                        .is_none_or(|(slot, default)| {
                            fields
                                .values
                                .get(slot / METADATA_FIELD_PAGE_SIZE)
                                .and_then(Option::as_ref)
                                .is_none_or(|values| {
                                    &values[slot % METADATA_FIELD_PAGE_SIZE] == default
                                })
                        })
                })
            })
        })
    }

    fn store_field(
        &self,
        world: &mut World,
        entity: Entity,
        name: &str,
        value: DmValue,
    ) -> Result<(), EcsVmError> {
        let field = *self
            .field_name_ids
            .get(name)
            .ok_or_else(|| EcsVmError::UnknownField(name.into()))?;
        let entity_id = entity;
        let mut entity = world
            .get_entity_mut(entity)
            .map_err(|_| EcsVmError::InvalidEntity(entity))?;
        let mut fields = entity
            .get_mut::<MetadataFieldSlots>()
            .ok_or(EcsVmError::InvalidEntity(entity_id))?;
        self.store_field_slot(&mut fields, field, value)
    }

    fn store_field_token(
        &self,
        world: &mut World,
        entity: Entity,
        field: u32,
        value: DmValue,
    ) -> Result<(), EcsVmError> {
        let entity_id = entity;
        let mut entity = world
            .get_entity_mut(entity)
            .map_err(|_| EcsVmError::InvalidEntity(entity))?;
        let mut fields = entity
            .get_mut::<MetadataFieldSlots>()
            .ok_or(EcsVmError::InvalidEntity(entity_id))?;
        self.store_field_slot(&mut fields, field, value)
    }

    fn is_subtype(&self, mut type_id: u32, expected: u32) -> bool {
        loop {
            if type_id == expected {
                return true;
            }
            let Some(parent) = self
                .types
                .get(type_id as usize)
                .and_then(Option::as_ref)
                .and_then(|ty| ty.parent)
            else {
                return false;
            };
            type_id = parent;
        }
    }

    fn descendants_inclusive(&self, type_id: u32) -> Vec<u32> {
        self.descendants.get(&type_id).cloned().unwrap_or_default()
    }

    fn type_path(&self, type_id: u32) -> Option<String> {
        self.types
            .get(type_id as usize)
            .and_then(Option::as_ref)
            .map(|ty| ty.path.clone())
    }

    fn parent_type_id(&self, type_id: u32) -> Option<u32> {
        self.types
            .get(type_id as usize)
            .and_then(Option::as_ref)
            .and_then(|ty| ty.parent)
    }

    fn resolve_type_query(&self, query: &TypeQuery) -> ResolvedTypeQuery {
        match query {
            TypeQuery::Type(id) | TypeQuery::Object(id)
                if self.types.get(*id as usize).is_some_and(Option::is_some) =>
            {
                ResolvedTypeQuery::Type(*id)
            }
            TypeQuery::Path(path) => self
                .proc_paths
                .get(path)
                .cloned()
                .map(ResolvedTypeQuery::Procs)
                .unwrap_or_else(|| {
                    self.type_paths
                        .get(path)
                        .copied()
                        .map_or(ResolvedTypeQuery::Ignored, ResolvedTypeQuery::Type)
                }),
            _ => ResolvedTypeQuery::Ignored,
        }
    }

    fn initializer(&self, mut type_id: u32) -> Option<u32> {
        loop {
            let ty = self.types.get(type_id as usize)?.as_ref()?;
            if let Some(initializer) = ty.initializer {
                return Some(initializer);
            }
            type_id = ty.parent?;
        }
    }

    fn resolve_parent_initializer(&self, mut type_id: u32, current_proc: u32) -> Option<u32> {
        let mut found = false;
        while let Some(ty) = self.types.get(type_id as usize).and_then(Option::as_ref) {
            if let Some(initializer) = ty.initializer {
                if found {
                    return Some(initializer);
                }
                found = initializer == current_proc;
            }
            type_id = ty.parent?;
        }
        None
    }

    fn resolve_proc(&self, mut type_id: u32, name: &str, mut override_index: usize) -> Option<u32> {
        loop {
            let ty = self.types.get(type_id as usize)?.as_ref()?;
            if let Some(procedures) = ty.procedures.get(name) {
                // OpenDream serializes a same-type proc chain base-to-override.
                // DM dispatch starts at the newest override and `override_index`
                // counts toward progressively older implementations.
                if let Some(procedure) = procedures.iter().rev().nth(override_index) {
                    return Some(*procedure);
                }
                override_index = override_index.checked_sub(procedures.len())?;
            }
            type_id = ty.parent?;
        }
    }

    fn resolve_parent_proc(&self, mut type_id: u32, current_proc: u32, name: &str) -> Option<u32> {
        let mut found_current = false;
        loop {
            let ty = self.types.get(type_id as usize)?.as_ref()?;
            if let Some(procedures) = ty.procedures.get(name) {
                if found_current {
                    return procedures.last().copied();
                }
                if let Some(index) = procedures
                    .iter()
                    .position(|procedure| *procedure == current_proc)
                {
                    if index > 0 {
                        return procedures.get(index - 1).copied();
                    }
                    found_current = true;
                }
            }
            type_id = ty.parent?;
        }
    }

    fn transition_entity(
        &self,
        world: &mut World,
        entity: Entity,
        _from: u32,
        to: u32,
    ) -> Result<(), EcsVmError> {
        self.types
            .get(to as usize)
            .and_then(Option::as_ref)
            .ok_or(EcsVmError::UnknownType(to))?;
        let existing = world
            .get::<MetadataFieldSlots>(entity)
            .cloned()
            .ok_or(EcsVmError::InvalidEntity(entity))?;
        let destination = self
            .types
            .get(to as usize)
            .and_then(Option::as_ref)
            .ok_or(EcsVmError::UnknownType(to))?;
        let mut transitioned = MetadataFieldSlots {
            type_id: to,
            values: Vec::new(),
            override_count: 0,
        };
        for (&field, &slot) in destination.field_slots.iter() {
            if let Some(value) = self.field_slot_value(&existing, field) {
                if value != destination.field_defaults[slot] {
                    self.store_field_slot(&mut transitioned, field, value)?;
                }
            }
        }
        world
            .get_entity_mut(entity)
            .map_err(|_| EcsVmError::InvalidEntity(entity))?
            .insert(transitioned);
        Ok(())
    }
}

pub(crate) struct NoGeneratedRuntime;

impl GeneratedRuntime for NoGeneratedRuntime {
    fn initialize_entity(&self, _: &mut World, _: Entity, type_id: u32) -> Result<(), EcsVmError> {
        Err(EcsVmError::UnknownType(type_id))
    }

    fn load_field(&self, _: &World, _: Entity, name: &str) -> Result<DmValue, EcsVmError> {
        Err(EcsVmError::UnknownField(name.into()))
    }

    fn store_field(
        &self,
        _: &mut World,
        _: Entity,
        name: &str,
        _: DmValue,
    ) -> Result<(), EcsVmError> {
        Err(EcsVmError::UnknownField(name.into()))
    }

    fn is_subtype(&self, type_id: u32, expected: u32) -> bool {
        type_id == expected
    }

    fn transition_entity(
        &self,
        _: &mut World,
        _: Entity,
        _: u32,
        to: u32,
    ) -> Result<(), EcsVmError> {
        Err(EcsVmError::UnknownType(to))
    }
}

pub(crate) fn entity_type(world: &World, entity: Entity) -> Result<u32, EcsVmError> {
    world
        .get::<DmIdentity>(entity)
        .map(|identity| identity.type_id)
        .ok_or(EcsVmError::InvalidEntity(entity))
}
