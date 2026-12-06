//! Bevy-ECS execution prototype for verified RustyDream MIR.

pub mod auxmos;
mod iconforge;
mod inline_cache;

use bevy_ecs::prelude::*;
use parking_lot::RwLock as FastRwLock;
use rustydream_ir::mir::{
    self, BinaryOperation, BlockId, CallArguments, CallTarget, ConstantValue, OpenDreamOperand,
    Operation, Place, Terminator, UnaryOperation, ValueId,
};
use rustydream_ir::{Constant, Program, TypeDefinition};
use rustydream_savefile::{SaveValue, SavedObjectReference, Savefile, SavefileLimits};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, Mutex, OnceLock, RwLock, Weak,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn trace_procedure(procedure_id: u32) -> bool {
    static PROCEDURES: OnceLock<BTreeSet<u32>> = OnceLock::new();
    PROCEDURES
        .get_or_init(|| {
            std::env::var("RUSTYDREAM_TRACE_PROCEDURES")
                .ok()
                .into_iter()
                .flat_map(|value| {
                    value
                        .split(',')
                        .filter_map(|part| part.trim().parse::<u32>().ok())
                        .collect::<Vec<_>>()
                })
                .collect()
        })
        .contains(&procedure_id)
}

fn diagnostic_value_summary(value: &DmValue) -> String {
    match value {
        DmValue::Null => "null".into(),
        DmValue::Number(value) => format!("number({value})"),
        DmValue::String(value) => format!("string(len={})", value.len()),
        DmValue::Entity(value) => format!("entity({value:?})"),
        DmValue::Type(value) => format!("type({value})"),
        DmValue::Procedure(value) => format!("procedure({value})"),
        DmValue::Resource(value) => format!("resource({value})"),
        DmValue::Tuple(value) => format!("tuple(len={})", value.len()),
        DmValue::List(value) => format!("list(len={},id={})", value.len(), value.identity()),
        DmValue::AssociativeList(value) => {
            format!("assoc-list(len={},id={})", value.len(), value.identity())
        }
        DmValue::TypePath(value) => format!("type-path(len={})", value.len()),
        DmValue::ResourcePath(value) => format!("resource-path(len={})", value.len()),
        DmValue::OutputTarget(_) => "output-target".into(),
        DmValue::Raw(value) => format!("raw(len={})", value.len()),
    }
}

fn diagnostic_frame_locals(frame: &ExecutionFrame) -> String {
    frame
        .locals
        .iter()
        .enumerate()
        .map(|(index, value)| format!("{index}={}", diagnostic_value_summary(value)))
        .collect::<Vec<_>>()
        .join(",")
}

fn diagnostic_frame_values(frame: &ExecutionFrame) -> String {
    const MAX_VALUES: usize = 160;
    let start = frame.values.0.len().saturating_sub(MAX_VALUES);
    frame
        .values
        .0
        .iter()
        .enumerate()
        .skip(start)
        .filter_map(|(index, value)| {
            value
                .as_ref()
                .map(|value| format!("{index}={}", diagnostic_value_summary(value)))
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn trace_procedure_result(frame: &ExecutionFrame, return_to: Option<ValueId>, value: &DmValue) {
    static RESULTS: AtomicU64 = AtomicU64::new(0);
    if trace_procedure(frame.procedure_id) {
        let sample = RESULTS.fetch_add(1, Ordering::Relaxed);
        if sample < 32 || sample.is_power_of_two() {
            eprintln!(
                "DM_RESULT_TRACE sample={sample} procedure={} block={:?} instruction={} return_to={return_to:?} value={value:?} arguments={:?} locals={:?}",
                frame.procedure_id,
                frame.block_id,
                frame.instruction,
                frame.arguments,
                frame.locals
            );
        }
    }
}

fn trace_procedure_operation(
    frame: &ExecutionFrame,
    operation: &Operation,
    result: Option<&DmValue>,
) {
    static OPERATIONS: AtomicU64 = AtomicU64::new(0);
    if trace_procedure(frame.procedure_id) {
        let sample = OPERATIONS.fetch_add(1, Ordering::Relaxed);
        if sample < 64 || sample.is_power_of_two() {
            eprintln!(
                "DM_OPERATION_TRACE sample={sample} procedure={} block={:?} instruction={} operation={operation:?} result={result:?} locals={:?}",
                frame.procedure_id,
                frame.block_id,
                frame.instruction.saturating_sub(1),
                frame.locals
            );
        }
    }
}

pub(crate) fn trace_procedure_call(stage: &str, procedure_id: u32, arguments: &[DmValue]) {
    if trace_procedure(procedure_id)
        && matches!(
            arguments.first(),
            None | Some(DmValue::Null | DmValue::Number(0.0))
        )
    {
        eprintln!("DM_CALL_TRACE stage={stage} procedure={procedure_id} arguments={arguments:?}");
    }
}

/// Opaque ECS identity used for live DM objects and scheduler fibers.
pub type DmEntity = bevy_ecs::entity::Entity;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CachedFieldResolution {
    Semantic(SemanticField),
    Generated(Option<u32>),
    StaticGlobal(u32),
    RuntimeFallback,
}

/// Client-publication topology in BYOND's linear tile order: X changes
/// fastest, followed by Y, then Z. Entity bits are retained as opaque stable
/// identities only; the protocol layer assigns its own compact wire ids.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorldMapTopology {
    pub dimensions: [u32; 3],
    pub turf_entities: Vec<u64>,
    pub area_entities: Vec<u64>,
}

/// DM-visible appearance inputs captured after constructors and world startup.
/// Floating-point fields retain their f64 bits so deduplication is exact.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct AtomAppearanceSnapshot {
    pub name: String,
    pub description: String,
    pub icon: Option<String>,
    pub icon_state: String,
    pub direction: i32,
    pub opacity: bool,
    pub density: bool,
    pub luminosity: u8,
    pub layer_bits: u64,
    pub plane: i16,
    pub invisibility: u8,
    pub pixel_x: i16,
    pub pixel_y: i16,
    pub pixel_w: i16,
    pub pixel_z: i16,
    pub alpha: u8,
    pub color: Option<String>,
    pub blend_mode: u8,
    pub appearance_flags: u32,
}

const APPEARANCE_FIELDS: [&str; 19] = [
    "name",
    "desc",
    "icon",
    "icon_state",
    "dir",
    "opacity",
    "density",
    "luminosity",
    "layer",
    "plane",
    "invisibility",
    "pixel_x",
    "pixel_y",
    "pixel_w",
    "pixel_z",
    "alpha",
    "color",
    "blend_mode",
    "appearance_flags",
];

/// A mutable DM list with stable reference identity. Cloning this value clones
/// the reference, not the list contents, matching DM assignment semantics.
#[derive(Clone, Debug)]
pub struct DmList {
    data: Arc<FastRwLock<DmListData>>,
    globals: Option<GlobalListProxy>,
    object: Option<Entity>,
    savefile_dir: Option<SavefileDirProxy>,
    dirty: Option<Arc<AtomicBool>>,
    dirty_any: Option<Arc<AtomicBool>>,
    dirty_entity: Option<Entity>,
    dirty_queue: Option<Arc<Mutex<Vec<Entity>>>>,
    revision: Arc<AtomicU64>,
    reference_dirty: Arc<RwLock<Option<Weak<DmListReferenceDirty>>>>,
}

#[derive(Clone, Debug)]
struct GlobalListProxy {
    slots: Arc<FastRwLock<Vec<DmValue>>>,
    names: Arc<Vec<(String, usize)>>,
    reference_counts: Arc<Mutex<DmReferenceState>>,
    revision: Arc<AtomicU64>,
}

#[derive(Clone, Debug)]
struct SavefileDirProxy {
    state: Arc<Mutex<DmSavefileState>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct DmListData {
    values: Vec<DmValue>,
    associations: Vec<(DmValue, DmValue)>,
}

impl PartialEq for DmList {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.data, &other.data)
    }
}

impl DmList {
    pub fn new(values: Vec<DmValue>) -> Self {
        Self {
            data: Arc::new(FastRwLock::new(DmListData {
                values,
                associations: Vec::new(),
            })),
            globals: None,
            object: None,
            savefile_dir: None,
            dirty: None,
            dirty_any: None,
            dirty_entity: None,
            dirty_queue: None,
            revision: Arc::new(AtomicU64::new(0)),
            reference_dirty: Arc::new(RwLock::new(None)),
        }
    }

    pub fn associative(values: Vec<(DmValue, DmValue)>) -> Self {
        Self {
            data: Arc::new(FastRwLock::new(DmListData {
                values: values.iter().map(|(key, _)| key.clone()).collect(),
                associations: values,
            })),
            globals: None,
            object: None,
            savefile_dir: None,
            dirty: None,
            dirty_any: None,
            dirty_entity: None,
            dirty_queue: None,
            revision: Arc::new(AtomicU64::new(0)),
            reference_dirty: Arc::new(RwLock::new(None)),
        }
    }

    /// Construct the mixed entry stream emitted by OpenDream for a DM list
    /// literal. A null key denotes an ordinary positional value; a non-null
    /// key denotes an association whose key also occupies the list's ordered
    /// value sequence.
    fn from_literal_entries(entries: Vec<(DmValue, DmValue)>) -> Self {
        let mut values = Vec::with_capacity(entries.len());
        let mut associations = Vec::new();
        for (key, value) in entries {
            if matches!(key, DmValue::Null) {
                values.push(value);
            } else {
                if !values.contains(&key) {
                    values.push(key.clone());
                }
                if let Some((_, existing)) = associations
                    .iter_mut()
                    .find(|(candidate, _)| candidate == &key)
                {
                    *existing = value;
                } else {
                    associations.push((key, value));
                }
            }
        }
        Self {
            data: Arc::new(FastRwLock::new(DmListData {
                values,
                associations,
            })),
            globals: None,
            object: None,
            savefile_dir: None,
            dirty: None,
            dirty_any: None,
            dirty_entity: None,
            dirty_queue: None,
            revision: Arc::new(AtomicU64::new(0)),
            reference_dirty: Arc::new(RwLock::new(None)),
        }
    }

    fn global_vars(
        slots: Arc<FastRwLock<Vec<DmValue>>>,
        names: Vec<(String, usize)>,
        reference_counts: Arc<Mutex<DmReferenceState>>,
        revision: Arc<AtomicU64>,
    ) -> Self {
        Self {
            data: Arc::new(FastRwLock::new(DmListData::default())),
            globals: Some(GlobalListProxy {
                slots,
                names: Arc::new(names),
                reference_counts,
                revision,
            }),
            object: None,
            savefile_dir: None,
            dirty: None,
            dirty_any: None,
            dirty_entity: None,
            dirty_queue: None,
            revision: Arc::new(AtomicU64::new(0)),
            reference_dirty: Arc::new(RwLock::new(None)),
        }
    }

    fn appearance(
        dirty: Arc<AtomicBool>,
        dirty_any: Arc<AtomicBool>,
        entity: Entity,
        dirty_queue: Arc<Mutex<Vec<Entity>>>,
    ) -> Self {
        Self {
            data: Arc::new(FastRwLock::new(DmListData::default())),
            globals: None,
            object: None,
            savefile_dir: None,
            dirty: Some(dirty),
            dirty_any: Some(dirty_any),
            dirty_entity: Some(entity),
            dirty_queue: Some(dirty_queue),
            revision: Arc::new(AtomicU64::new(0)),
            reference_dirty: Arc::new(RwLock::new(None)),
        }
    }
    fn with_dirty(
        &self,
        dirty: Arc<AtomicBool>,
        dirty_any: Arc<AtomicBool>,
        entity: Entity,
        dirty_queue: Arc<Mutex<Vec<Entity>>>,
    ) -> Self {
        Self {
            data: self.data.clone(),
            globals: self.globals.clone(),
            object: self.object,
            savefile_dir: self.savefile_dir.clone(),
            dirty: Some(dirty),
            dirty_any: Some(dirty_any),
            dirty_entity: Some(entity),
            dirty_queue: Some(dirty_queue),
            revision: self.revision.clone(),
            reference_dirty: self.reference_dirty.clone(),
        }
    }
    fn object_vars(entity: Entity, names: Vec<String>) -> Self {
        Self {
            data: Arc::new(FastRwLock::new(DmListData {
                values: names.into_iter().map(DmValue::String).collect(),
                associations: Vec::new(),
            })),
            globals: None,
            object: Some(entity),
            savefile_dir: None,
            dirty: None,
            dirty_any: None,
            dirty_entity: None,
            dirty_queue: None,
            revision: Arc::new(AtomicU64::new(0)),
            reference_dirty: Arc::new(RwLock::new(None)),
        }
    }
    fn object_entity(&self) -> Option<Entity> {
        self.object
    }
    fn savefile_dir(state: Arc<Mutex<DmSavefileState>>) -> Self {
        Self {
            data: Arc::new(FastRwLock::new(DmListData::default())),
            globals: None,
            object: None,
            savefile_dir: Some(SavefileDirProxy { state }),
            dirty: None,
            dirty_any: None,
            dirty_entity: None,
            dirty_queue: None,
            revision: Arc::new(AtomicU64::new(0)),
            reference_dirty: Arc::new(RwLock::new(None)),
        }
    }
    fn mark_dirty(&self) {
        self.revision.fetch_add(1, Ordering::Relaxed);
        if let Some(dirty) = self
            .reference_dirty
            .read()
            .expect("DM list reference-dirty lock poisoned")
            .as_ref()
            .and_then(Weak::upgrade)
        {
            dirty
                .lists
                .lock()
                .expect("DM dirty-list queue lock poisoned")
                .insert(self.identity(), self.clone());
        }
        if let Some(dirty) = &self.dirty
            && !dirty.swap(true, Ordering::AcqRel)
            && let (Some(entity), Some(queue)) = (self.dirty_entity, &self.dirty_queue)
        {
            queue
                .lock()
                .expect("appearance dirty queue lock poisoned")
                .push(entity);
        }
        if let Some(dirty_any) = &self.dirty_any {
            dirty_any.store(true, Ordering::Release);
        }
    }
    fn revision(&self) -> u64 {
        self.revision.load(Ordering::Relaxed)
    }

    pub fn len(&self) -> usize {
        if let Some(proxy) = &self.savefile_dir {
            return savefile_directory_entries(&proxy.state)
                .map(|entries| entries.len())
                .unwrap_or(0);
        }
        self.globals
            .as_ref()
            .map_or_else(|| self.data.read().values.len(), |proxy| proxy.names.len())
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn values(&self) -> Vec<DmValue> {
        if let Some(proxy) = &self.savefile_dir {
            return savefile_directory_entries(&proxy.state)
                .unwrap_or_default()
                .into_iter()
                .map(DmValue::String)
                .collect();
        }
        if let Some(proxy) = &self.globals {
            return proxy
                .names
                .iter()
                .map(|(name, _)| DmValue::String(name.clone()))
                .collect();
        }
        self.data.read().values.clone()
    }

    /// Stable within this process and used only while crossing host APIs.
    pub fn identity(&self) -> u64 {
        Arc::as_ptr(&self.data) as usize as u64
    }

    pub fn get(&self, key: &DmValue) -> DmValue {
        if let Some(proxy) = &self.savefile_dir {
            return dm_list_index(key)
                .and_then(|index| {
                    savefile_directory_entries(&proxy.state)
                        .ok()?
                        .get(index)
                        .cloned()
                })
                .map(DmValue::String)
                .unwrap_or(DmValue::Null);
        }
        if let Some(proxy) = &self.globals {
            let index = match key {
                DmValue::String(name) => proxy
                    .names
                    .iter()
                    .find(|(candidate, _)| candidate == name)
                    .map(|(_, index)| *index),
                _ => dm_list_index(key)
                    .and_then(|position| proxy.names.get(position).map(|(_, index)| *index)),
            };
            return index
                .and_then(|index| proxy.slots.read().get(index).cloned())
                .unwrap_or(DmValue::Null);
        }
        let data = self.data.read();
        if let Some((_, value)) = data
            .associations
            .iter()
            .find(|(candidate, _)| candidate == key)
        {
            return value.clone();
        }
        dm_list_index(key)
            .and_then(|index| data.values.get(index).cloned())
            .unwrap_or(DmValue::Null)
    }

    pub fn set(&self, key: DmValue, value: DmValue) -> Result<(), EcsVmError> {
        if let Some(proxy) = &self.savefile_dir {
            let index = dm_list_index(&key).ok_or_else(|| {
                EcsVmError::Savefile(format!("invalid index on savefile dir list: {key:?}"))
            })?;
            let DmValue::String(new_name) = value else {
                return Err(EcsVmError::Savefile(
                    "savefile dir entries must be text".into(),
                ));
            };
            let entries = savefile_directory_entries(&proxy.state)?;
            let old_name = entries.get(index).ok_or_else(|| {
                EcsVmError::Savefile(format!("savefile dir index {} is out of bounds", index + 1))
            })?;
            return with_savefile_state(&proxy.state, |savefile, _| {
                savefile.rename_tree(old_name, &new_name).map(|_| ())
            });
        }
        if let Some(proxy) = &self.globals {
            let index = match &key {
                DmValue::String(name) => proxy
                    .names
                    .iter()
                    .find(|(candidate, _)| candidate == name)
                    .map(|(_, index)| *index),
                _ => dm_list_index(&key)
                    .and_then(|position| proxy.names.get(position).map(|(_, index)| *index)),
            }
            .ok_or_else(|| EcsVmError::UnknownField(dm_string(&key)))?;
            let previous = {
                let mut slots = proxy.slots.write();
                let slot = slots
                    .get_mut(index)
                    .ok_or(EcsVmError::InvalidGlobal(index as u32))?;
                std::mem::replace(slot, value)
            };
            let replacement = proxy.slots.read()[index].clone();
            adjust_persistent_value_roots(
                &proxy.reference_counts,
                Some(&previous),
                Some(&replacement),
            );
            proxy.revision.fetch_add(1, Ordering::Release);
            return Ok(());
        }
        self.mark_dirty();
        let mut data = self.data.write();
        if let Some((_, existing)) = data
            .associations
            .iter_mut()
            .find(|(candidate, _)| candidate == &key)
        {
            *existing = value;
            return Ok(());
        }
        if let Some(index) = dm_list_index(&key) {
            if index >= data.values.len() {
                data.values.resize(index + 1, DmValue::Null);
            }
            data.values[index] = value;
            return Ok(());
        }
        data.associations.push((key.clone(), value));
        if !data.values.contains(&key) {
            data.values.push(key);
        }
        Ok(())
    }

    pub fn set_len(&self, length: usize) {
        if self.savefile_dir.is_some() {
            return;
        }
        self.mark_dirty();
        self.data.write().values.resize(length, DmValue::Null);
    }

    fn association_entries(&self) -> Vec<(DmValue, DmValue)> {
        self.data.read().associations.clone()
    }

    /// DM list Copy() is a shallow container copy: values retain their object/list
    /// identities, while subsequent mutations affect a distinct list.
    pub fn shallow_copy(&self) -> Self {
        let data = self.data.read().clone();
        Self {
            data: Arc::new(FastRwLock::new(data)),
            globals: None,
            object: None,
            savefile_dir: None,
            dirty: None,
            dirty_any: None,
            dirty_entity: None,
            dirty_queue: None,
            revision: Arc::new(AtomicU64::new(0)),
            reference_dirty: Arc::new(RwLock::new(None)),
        }
    }

    pub fn cut(&self, start: usize, end: usize) {
        if self.savefile_dir.is_some() {
            return;
        }
        self.mark_dirty();
        let mut data = self.data.write();
        let start = start.max(1).min(data.values.len() + 1);
        let end = if end == 0 {
            data.values.len() + 1
        } else {
            end.min(data.values.len() + 1)
        };
        if end <= start {
            return;
        }
        let removed: Vec<_> = data.values.drain(start - 1..end - 1).collect();
        data.associations.retain(|(key, _)| !removed.contains(key));
    }

    pub fn combine(&self, value: &DmValue) -> Result<(), EcsVmError> {
        if let Some(proxy) = &self.savefile_dir {
            let additions = match value {
                DmValue::List(list) | DmValue::AssociativeList(list) => list.values(),
                value => vec![value.clone()],
            };
            for value in additions {
                let DmValue::String(name) = value else {
                    return Err(EcsVmError::Savefile(
                        "savefile dir entries must be text".into(),
                    ));
                };
                with_savefile_state(&proxy.state, |savefile, _| savefile.add_directory(&name))?;
            }
            return Ok(());
        }
        self.mark_dirty();
        let additions = match value {
            DmValue::List(list) | DmValue::AssociativeList(list) => list.data.read().clone(),
            value => DmListData {
                values: vec![value.clone()],
                associations: Vec::new(),
            },
        };
        let mut data = self.data.write();
        for value in additions.values {
            if !data.values.contains(&value) {
                data.values.push(value.clone());
                if let Some((_, associated)) =
                    additions.associations.iter().find(|(key, _)| key == &value)
                {
                    data.associations.push((value, associated.clone()));
                }
            }
        }
        Ok(())
    }

    /// DM's list `&=` operator keeps the left-hand ordering and associations,
    /// removing entries which are not present in the right-hand value/list.
    pub fn mask(&self, value: &DmValue) -> Result<(), EcsVmError> {
        if self.savefile_dir.is_some() {
            return Err(EcsVmError::Savefile(
                "savefile directory lists do not support masking".into(),
            ));
        }
        let allowed = match value {
            DmValue::List(list) | DmValue::AssociativeList(list) => list.values(),
            value => vec![value.clone()],
        };
        self.mark_dirty();
        let mut data = self.data.write();
        data.values.retain(|entry| allowed.contains(entry));
        let retained = data.values.clone();
        data.associations.retain(|(key, _)| retained.contains(key));
        Ok(())
    }

    pub fn insert(&self, index: usize, value: DmValue) {
        if let Some(proxy) = &self.savefile_dir {
            // Savefile dir lists have no positional insertion; Add() creates a
            // child and sorted enumeration determines its visible position.
            let _ = index;
            if let DmValue::String(name) = value {
                let _ =
                    with_savefile_state(&proxy.state, |savefile, _| savefile.add_directory(&name));
            }
            return;
        }
        self.mark_dirty();
        let mut data = self.data.write();
        let index = index.saturating_sub(1).min(data.values.len());
        data.values.insert(index, value);
    }

    pub fn push(&self, value: DmValue) -> Result<(), EcsVmError> {
        if let Some(proxy) = &self.savefile_dir {
            let DmValue::String(name) = value else {
                return Err(EcsVmError::Savefile(
                    "savefile dir entries must be text".into(),
                ));
            };
            return with_savefile_state(&proxy.state, |savefile, _| savefile.add_directory(&name));
        }
        self.mark_dirty();
        self.data.write().values.push(value);
        Ok(())
    }

    pub fn contains(&self, value: &DmValue) -> bool {
        if self.savefile_dir.is_some() {
            return self.values().contains(value);
        }
        self.data.read().values.contains(value)
    }

    pub fn swap(&self, first: usize, second: usize) -> Result<(), EcsVmError> {
        self.mark_dirty();
        let mut data = self.data.write();
        if first == 0 || second == 0 || first > data.values.len() || second > data.values.len() {
            return Err(EcsVmError::Unsupported(format!(
                "list.Swap index out of bounds: first={first} second={second} len={}",
                data.values.len()
            )));
        }
        data.values.swap(first - 1, second - 1);
        Ok(())
    }

    pub fn remove(&self, value: &DmValue) -> bool {
        if let Some(proxy) = &self.savefile_dir {
            if let DmValue::String(name) = value {
                return with_savefile_state(&proxy.state, |savefile, _| {
                    savefile.remove_tree(name).map(|_| ())
                })
                .is_ok();
            }
            return false;
        }
        self.mark_dirty();
        let removals = match value {
            DmValue::List(list) | DmValue::AssociativeList(list) => list.values(),
            value => vec![value.clone()],
        };
        let mut data = self.data.write();
        let mut removed = false;
        for removal in removals {
            if let Some(index) = data.values.iter().position(|value| value == &removal) {
                data.values.remove(index);
                if let Some(index) = data
                    .associations
                    .iter()
                    .position(|(key, _)| key == &removal)
                {
                    data.associations.remove(index);
                }
                removed = true;
            }
        }
        removed
    }

    pub fn find(&self, value: &DmValue, start: usize, end: usize) -> usize {
        if self.savefile_dir.is_some() {
            let values = self.values();
            return find_in_values(&values, value, start, end);
        }
        let data = self.data.read();
        find_in_values(&data.values, value, start, end)
    }
}

fn find_in_values(values: &[DmValue], value: &DmValue, start: usize, end: usize) -> usize {
    let start = start.max(1);
    let end = if end == 0 {
        values.len() + 1
    } else {
        end.min(values.len() + 1)
    };
    (start..end)
        .find(|index| values.get(index - 1) == Some(value))
        .unwrap_or(0)
}

fn dm_list_index(key: &DmValue) -> Option<usize> {
    let DmValue::Number(index) = key else {
        return None;
    };
    (*index >= 1.0 && index.is_finite() && index.fract() == 0.0).then(|| *index as usize - 1)
}

fn open_dream_json_value(value: &serde_json::Value) -> Result<DmValue, EcsVmError> {
    let invalid = |message: String| {
        EcsVmError::Unsupported(format!("invalid OpenDream variable override: {message}"))
    };
    Ok(match value {
        serde_json::Value::Null => DmValue::Null,
        serde_json::Value::Bool(value) => DmValue::Number(u8::from(*value) as f64),
        serde_json::Value::Number(value) => DmValue::Number(
            value
                .as_f64()
                .ok_or_else(|| invalid(format!("number {value}")))?,
        ),
        serde_json::Value::String(value) => DmValue::String(value.clone()),
        serde_json::Value::Array(_) => {
            return Err(invalid("bare JSON arrays are not DM values".into()));
        }
        serde_json::Value::Object(object) => {
            let kind = object
                .get("type")
                .and_then(serde_json::Value::as_u64)
                .ok_or_else(|| invalid("typed object has no numeric `type`".into()))?;
            match kind {
                0 => DmValue::ResourcePath(
                    object
                        .get("resourcePath")
                        .and_then(serde_json::Value::as_str)
                        .ok_or_else(|| invalid("resource has no path".into()))?
                        .into(),
                ),
                1 => DmValue::Type(
                    object
                        .get("value")
                        .and_then(serde_json::Value::as_u64)
                        .and_then(|value| u32::try_from(value).ok())
                        .ok_or_else(|| invalid("type has no valid id".into()))?,
                ),
                2 => DmValue::Procedure(
                    object
                        .get("value")
                        .and_then(serde_json::Value::as_u64)
                        .and_then(|value| u32::try_from(value).ok())
                        .ok_or_else(|| invalid("procedure has no valid id".into()))?,
                ),
                3 | 6 => {
                    let values = object
                        .get("values")
                        .and_then(serde_json::Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    let list = if kind == 6 {
                        DmList::associative(Vec::new())
                    } else {
                        DmList::new(Vec::new())
                    };
                    for item in values {
                        if let serde_json::Value::Object(pair) = &item
                            && !pair.contains_key("type")
                        {
                            let key = pair
                                .get("key")
                                .ok_or_else(|| invalid("list pair has no key".into()))?;
                            let value = pair
                                .get("value")
                                .ok_or_else(|| invalid("list pair has no value".into()))?;
                            list.set(open_dream_json_value(key)?, open_dream_json_value(value)?)?;
                        } else if kind == 3 {
                            let index = list.len() + 1;
                            list.set(DmValue::Number(index as f64), open_dream_json_value(&item)?)?;
                        } else {
                            return Err(invalid("associative list entry is not a pair".into()));
                        }
                    }
                    if kind == 6 {
                        DmValue::AssociativeList(list)
                    } else {
                        DmValue::List(list)
                    }
                }
                4 => DmValue::Number(f64::INFINITY),
                5 => DmValue::Number(f64::NEG_INFINITY),
                _ => return Err(invalid(format!("unknown typed value {kind}"))),
            }
        }
    })
}

mod generator;
pub mod map_loader;
mod native;
mod runtime;
pub use generator::{
    GeneratedEcsProject, GeneratedProcInfo, GenerationReport, generate_sharded_type_layers,
};
pub use native::{NativeConversion, dm_to_native, native_to_dm};
pub use native::{NativeMatrix, NativeStartupObject};
pub use runtime::{
    DmOutputEvent, DmUiEvent, DmVerbInfo, GeneratedRuntime, MetadataRuntime, SemanticField,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GeneratedTypeInfo {
    pub id: u32,
    pub parent: Option<u32>,
    pub initializer: Option<u32>,
    pub path: &'static str,
    pub has_component: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GeneratedFieldInfo {
    pub owner: u32,
    pub slot: u16,
    pub name: &'static str,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DmValue {
    Null,
    Number(f64),
    String(String),
    Entity(Entity),
    Type(u32),
    Procedure(u32),
    Resource(u32),
    Tuple(Vec<DmValue>),
    List(DmList),
    AssociativeList(DmList),
    TypePath(String),
    ResourcePath(String),
    OutputTarget(DmOutputTarget),
    /// Lossless representation for constants not yet assigned executable DM semantics.
    Raw(String),
}

/// Compact storage for generated ECS fields. Most DM object fields are null,
/// numeric, or opaque identities; keeping those variants inline avoids paying
/// the size of `String`, `Vec`, and `DmList` in every archetype row. Complex
/// values retain their exact representation behind one allocation.
#[derive(Debug)]
pub enum DmFieldValue {
    Null,
    Number(f64),
    Entity(Entity),
    Type(u32),
    Procedure(u32),
    Resource(u32),
    Complex(Box<DmValue>),
}

impl DmFieldValue {
    pub fn get(&self) -> DmValue {
        match self {
            Self::Null => DmValue::Null,
            Self::Number(value) => DmValue::Number(*value),
            Self::Entity(value) => DmValue::Entity(*value),
            Self::Type(value) => DmValue::Type(*value),
            Self::Procedure(value) => DmValue::Procedure(*value),
            Self::Resource(value) => DmValue::Resource(*value),
            Self::Complex(value) => value.as_ref().clone(),
        }
    }

    pub fn set(&mut self, value: DmValue) {
        *self = value.into();
    }
}

impl From<DmValue> for DmFieldValue {
    fn from(value: DmValue) -> Self {
        match value {
            DmValue::Null => Self::Null,
            DmValue::Number(value) => Self::Number(value),
            DmValue::Entity(value) => Self::Entity(value),
            DmValue::Type(value) => Self::Type(value),
            DmValue::Procedure(value) => Self::Procedure(value),
            DmValue::Resource(value) => Self::Resource(value),
            value => Self::Complex(Box::new(value)),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DmOutputTarget {
    WorldLog,
    Entity(Entity),
}

impl DmValue {
    pub fn list(values: Vec<DmValue>) -> Self {
        Self::List(DmList::new(values))
    }

    pub fn associative_list(values: Vec<(DmValue, DmValue)>) -> Self {
        Self::AssociativeList(DmList::associative(values))
    }

    fn list_literal(entries: Vec<(DmValue, DmValue)>) -> Self {
        Self::AssociativeList(DmList::from_literal_entries(entries))
    }

    pub fn truthy(&self) -> bool {
        !matches!(self, Self::Null | Self::Number(0.0))
            && !matches!(self, Self::String(value) if value.is_empty())
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct DmIdentity {
    pub type_id: u32,
}

/// Host state for a DM `/savefile` object.  The tree is shared by canonical
/// filename within one VM, while navigation and EOF remain per DM handle.
#[derive(Component, Clone)]
struct DmSavefile {
    state: Arc<Mutex<DmSavefileState>>,
}

struct DmSavefileState {
    backing: Arc<Mutex<Savefile>>,
    name: String,
    current_dir: String,
    eof: bool,
    temporary_path: Option<PathBuf>,
}

impl std::fmt::Debug for DmSavefileState {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("DmSavefileState")
            .field("name", &self.name)
            .field("current_dir", &self.current_dir)
            .field("eof", &self.eof)
            .field("temporary_path", &self.temporary_path)
            .finish_non_exhaustive()
    }
}

fn savefile_error(error: impl std::fmt::Display) -> EcsVmError {
    EcsVmError::Savefile(error.to_string())
}

fn with_savefile_state<T>(
    state: &Arc<Mutex<DmSavefileState>>,
    operation: impl FnOnce(
        &mut Savefile,
        &mut DmSavefileState,
    ) -> Result<T, rustydream_savefile::SavefileError>,
) -> Result<T, EcsVmError> {
    let mut state = state
        .lock()
        .map_err(|_| EcsVmError::Savefile("savefile handle lock poisoned".into()))?;
    let backing = state.backing.clone();
    let current_dir = state.current_dir.clone();
    let mut savefile = backing
        .lock()
        .map_err(|_| EcsVmError::Savefile("savefile backing lock poisoned".into()))?;
    savefile
        .set_current_dir(&current_dir)
        .map_err(savefile_error)?;
    operation(&mut savefile, &mut state).map_err(savefile_error)
}

fn savefile_directory_entries(
    state: &Arc<Mutex<DmSavefileState>>,
) -> Result<Vec<String>, EcsVmError> {
    with_savefile_state(state, |savefile, _| Ok(savefile.directory_entries()))
}

#[derive(Component, Debug)]
pub(crate) struct DmAppearanceLists {
    overlays: FastRwLock<Option<Box<DmList>>>,
    underlays: FastRwLock<Option<Box<DmList>>>,
    dirty: Arc<AtomicBool>,
}
#[derive(Resource, Clone)]
struct AppearanceDirtyAny(Arc<AtomicBool>);
#[derive(Resource, Clone)]
struct AppearanceDirtyQueue(Arc<Mutex<Vec<Entity>>>);
#[derive(Debug)]
pub(crate) struct DmObjectVars {
    entity: Entity,
    list: OnceLock<Box<DmList>>,
    verbs: OnceLock<Box<DmList>>,
    builtin_lists: OnceLock<Box<RwLock<BTreeMap<String, DmList>>>>,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
struct DmClientMob(Entity);

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
struct DmMobClient(Entity);

#[derive(Clone, Debug, Default)]
struct DmControlState {
    kind: String,
    properties: BTreeMap<String, String>,
}
impl DmObjectVars {
    pub(crate) fn new(entity: Entity) -> Self {
        Self {
            entity,
            list: OnceLock::new(),
            verbs: OnceLock::new(),
            builtin_lists: OnceLock::new(),
        }
    }

    fn builtin_list(&self, name: &str) -> DmList {
        let lists = self
            .builtin_lists
            .get_or_init(|| Box::new(RwLock::new(BTreeMap::new())));
        if let Some(list) = lists
            .read()
            .expect("DM builtin-list lock poisoned")
            .get(name)
            .cloned()
        {
            return list;
        }
        let mut lists = lists.write().expect("DM builtin-list lock poisoned");
        lists
            .entry(name.into())
            .or_insert_with(|| DmList::new(Vec::new()))
            .clone()
    }

    fn verbs(&self, runtime: &dyn GeneratedRuntime, type_id: u32) -> DmList {
        self.verbs
            .get_or_init(|| {
                Box::new(DmList::new(
                    runtime
                        .type_verbs(type_id)
                        .into_iter()
                        .map(DmValue::Procedure)
                        .collect(),
                ))
            })
            .as_ref()
            .clone()
    }

    fn list(&self, runtime: &dyn GeneratedRuntime, type_id: u32) -> DmList {
        self.list
            .get_or_init(|| {
                Box::new(DmList::object_vars(
                    self.entity,
                    runtime.visible_field_names(type_id),
                ))
            })
            .as_ref()
            .clone()
    }
}

pub(crate) fn appearance_lists(
    runtime: &dyn GeneratedRuntime,
    type_id: u32,
    _entity: Entity,
    _dirty_any: Arc<AtomicBool>,
    _dirty_queue: Arc<Mutex<Vec<Entity>>>,
) -> Option<DmAppearanceLists> {
    let is_path = |path: &str| matches!(runtime.resolve_type_query(&rustydream_native_core::TypeQuery::Path(path.into())), rustydream_native_core::ResolvedTypeQuery::Type(root) if runtime.is_subtype(type_id, root));
    if !is_path("/atom") && !is_path("/image") {
        return None;
    }
    let dirty = Arc::new(AtomicBool::new(false));
    Some(DmAppearanceLists {
        overlays: FastRwLock::new(None),
        underlays: FastRwLock::new(None),
        dirty,
    })
}

#[derive(Component, Debug)]
pub struct MirFiber {
    pub procedure: u32,
    pub state: FiberState,
}

#[derive(Component, Clone, Debug)]
struct FiberExecution {
    arguments: Vec<DmValue>,
    source: Option<Entity>,
    usr: Option<Entity>,
    block: BlockId,
    incoming: Vec<DmValue>,
    stop_before: Option<BlockId>,
    wake_tick: u64,
}

/// Marks scheduler storage owned by a world-thread pool. Terminal fibers with
/// this marker keep their execution allocation and can be reset in place.
#[derive(Component)]
struct ReusableFiber;

/// Scheduler storage for DM-created asynchronous work (`spawn` and detached
/// `waitfor = FALSE` continuations). DM has no fiber handle through which this
/// terminal state can be observed, so the ECS entity is reclaimed as soon as
/// execution completes or fails.
#[derive(Component)]
struct DetachedFiber;

#[derive(Component, Debug)]
struct SuspendedFrames(Vec<ExecutionFrame>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct OrdinaryNativeResume {
    block: u32,
    instruction: Option<usize>,
}

#[derive(Clone, Debug)]
struct OrdinaryNativeActivation {
    procedure_id: u32,
    arguments: Vec<DmValue>,
    block: u32,
    instruction: Option<usize>,
    spills: ValueSlots,
    locals: Vec<DmValue>,
}

/// Heap-owned state for one active DM procedure.  Keeping this state outside
/// the Rust call stack is essential: real DM programs routinely enter hundreds
/// of constructors and helper procs before unwinding.
#[derive(Clone, Debug)]
struct ExecutionFrame {
    procedure_id: u32,
    procedure: Arc<mir::Procedure>,
    arguments: Vec<DmValue>,
    source: Option<Entity>,
    /// The DM user which initiated this execution chain. Unlike `src`, this is
    /// inherited when a call changes its receiver.
    usr: Option<Entity>,
    block_id: BlockId,
    block_index: usize,
    incoming: Vec<DmValue>,
    stop_before: Option<BlockId>,
    instruction: usize,
    values: ValueSlots,
    locals: Vec<DmValue>,
    enumerators: EnumeratorSlots,
    return_value: DmValue,
    args_list: DmList,
    args_list_is_live: bool,
    observed_args_revision: u64,
    /// MIR value in the caller which receives this frame's result.
    return_to: Option<ValueId>,
    continuation: CallContinuation,
    /// `set waitfor = FALSE`: execute inline until the first real suspension,
    /// then detach this frame and its descendants into their own fiber.
    detach_on_suspend: bool,
    native_continuation: Option<rustydream_jit::NativeContinuation>,
    ordinary_native_resume: Option<OrdinaryNativeResume>,
    /// Suspended ordinary activations in leaf-to-root order. A completed leaf
    /// result is injected into the next caller's call-result slot before that
    /// activation resumes at its generated after-call label.
    ordinary_native_stack: Vec<OrdinaryNativeActivation>,
    full_native_continuation: Option<rustydream_jit::NativeContinuation>,
    full_native_arguments: Vec<rustydream_jit::NativeValue>,
    /// Canonical argument snapshot corresponding to `full_native_arguments`.
    /// Arguments are normally immutable, so retaining it avoids marshalling
    /// the complete vector at every semantic runtime-helper boundary.
    full_native_argument_snapshot: Vec<DmValue>,
    /// Canonical dynamic payloads indexed directly by compiler-assigned
    /// ValueId. This survives MIR block resets; dense slots avoid hashing and
    /// lookup reconstruction on every native runtime operand.
    full_native_canonical_spills: ValueSlots,
    /// Native shadow stack owned by a call instruction while a proven
    /// non-suspending callee runs under the same generated-code poll. It is
    /// retained across scheduler fuel yields, so the call is never replayed.
    full_native_inline_frames: Vec<ExecutionFrame>,
}

#[derive(Clone, Debug, Default)]
struct EnumeratorSlots(Vec<Option<(Vec<DmValue>, usize)>>);

impl EnumeratorSlots {
    fn get_mut(&mut self, id: &u32) -> Option<&mut (Vec<DmValue>, usize)> {
        self.0.get_mut(*id as usize).and_then(Option::as_mut)
    }

    fn insert(&mut self, id: u32, value: (Vec<DmValue>, usize)) {
        let index = id as usize;
        if index >= self.0.len() {
            self.0.resize_with(index + 1, || None);
        }
        self.0[index] = Some(value);
    }

    fn remove(&mut self, id: &u32) -> Option<(Vec<DmValue>, usize)> {
        self.0.get_mut(*id as usize).and_then(Option::take)
    }

    fn iter(&self) -> impl Iterator<Item = (u32, &(Vec<DmValue>, usize))> {
        self.0
            .iter()
            .enumerate()
            .filter_map(|(id, value)| Some((u32::try_from(id).ok()?, value.as_ref()?)))
    }
}

#[derive(Debug)]
struct PendingCall {
    procedure: u32,
    arguments: Vec<DmValue>,
    source: Option<Entity>,
    continuation: CallContinuation,
}

#[derive(Clone, Debug)]
enum CallContinuation {
    /// Return the procedure result directly, or package it as the output of an
    /// OpenDream instruction when `output_count` is present.
    Value { output_count: Option<u16> },
    /// Ignore the initializer's result, then run `New` (if present) before
    /// returning the newly allocated entity to the original caller.
    ConstructorInitializer {
        entity: Entity,
        arguments: Vec<DmValue>,
        new_procedure: Option<u32>,
        output_count: u16,
    },
    /// Ignore `New`'s result and return the constructed entity.
    ConstructorNew { entity: Entity, output_count: u16 },
    /// Finish invalidating an object after its DM `Del()` override returns.
    /// The entity deliberately remains live while that frame runs so cleanup
    /// code can still read and mutate `src` and objects which point at it.
    DeleteObject { entity: Entity, output_count: u16 },
}

/// An object whose DM deletion lifecycle has started but whose `Del()` frame
/// has not returned yet. BYOND keeps `src` usable during `Del`; separating
/// this state from the final ECS despawn also makes recursive `del(src)`
/// idempotent.
#[derive(Component, Clone, Copy, Debug)]
struct DmDeleting;

enum OperationEffect {
    Value(Option<DmValue>),
    Call(PendingCall),
    Prompt(PendingPrompt),
}

#[derive(Clone, Debug)]
struct PendingPrompt {
    recipient: DmValue,
    type_mask: u32,
    title: String,
    message: String,
    default_value: DmValue,
    choices: Option<DmList>,
}

#[derive(Clone, Debug)]
struct ValueSlots(Vec<Option<DmValue>>);

impl ValueSlots {
    fn for_block(block: &mir::BasicBlock) -> Self {
        let maximum = block
            .parameters
            .iter()
            .map(|parameter| parameter.value.0 as usize)
            .chain(
                block
                    .instructions
                    .iter()
                    .filter_map(|instruction| instruction.result.map(|value| value.0 as usize)),
            )
            .max();
        Self(vec![None; maximum.map_or(0, |value| value + 1)])
    }

    fn get(&self, id: &ValueId) -> Option<&DmValue> {
        self.0.get(id.0 as usize).and_then(Option::as_ref)
    }

    fn insert(&mut self, id: ValueId, value: DmValue) {
        let index = id.0 as usize;
        if index >= self.0.len() {
            self.0.resize(index + 1, None);
        }
        self.0[index] = Some(value);
    }

    fn reset_for_block(&mut self, block: &mir::BasicBlock) {
        let maximum = block
            .parameters
            .iter()
            .map(|parameter| parameter.value.0 as usize)
            .chain(
                block
                    .instructions
                    .iter()
                    .filter_map(|instruction| instruction.result.map(|value| value.0 as usize)),
            )
            .max()
            .map_or(0, |value| value + 1);
        self.0.clear();
        self.0.resize(maximum, None);
    }
}

enum FrameEffect {
    Call {
        call: PendingCall,
        return_to: Option<ValueId>,
    },
    Return(DmValue),
    Prompt {
        request: PendingPrompt,
        return_to: Option<ValueId>,
    },
}

enum FrameRun {
    Complete(DmValue),
    Yielded,
    Sleeping(u64),
    WaitingForPrompt {
        request: PendingPrompt,
        return_to: Option<ValueId>,
    },
}

#[derive(Resource, Default)]
struct DmClock(u64);

/// DM-visible `/world.time`, kept separate from the internal scheduler clock
/// so staged map construction does not age the live game world.
#[derive(Resource, Default)]
struct DmWorldTime {
    elapsed: Duration,
    running: bool,
}

impl DmWorldTime {
    fn deciseconds(&self) -> u64 {
        u64::try_from(self.elapsed.as_millis().saturating_div(100)).unwrap_or(u64::MAX)
    }
}

#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct DmAnimationQueue {
    frames: Vec<DmAnimationFrame>,
}

#[derive(Clone, Debug, PartialEq)]
struct DmAnimationFrame {
    end_tick: u64,
    properties: BTreeMap<String, DmValue>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FiberState {
    Ready,
    WaitingForInput(u32),
    Complete(DmValue),
    Failed(EcsVmError),
}

#[derive(Clone, Default)]
struct GlobalSlots(Arc<FastRwLock<Vec<DmValue>>>);
struct SlotOption(Option<DmValue>);
impl SlotOption {
    fn cloned(self) -> Option<DmValue> {
        self.0
    }
}
struct GlobalSlotMut<'a> {
    guard: parking_lot::RwLockWriteGuard<'a, Vec<DmValue>>,
    index: usize,
}
impl Deref for GlobalSlotMut<'_> {
    type Target = DmValue;
    fn deref(&self) -> &DmValue {
        &self.guard[self.index]
    }
}
impl DerefMut for GlobalSlotMut<'_> {
    fn deref_mut(&mut self) -> &mut DmValue {
        &mut self.guard[self.index]
    }
}
impl GlobalSlots {
    fn get(&self, index: usize) -> SlotOption {
        SlotOption(self.0.read().get(index).cloned())
    }
    fn get_mut(&self, index: usize) -> Option<GlobalSlotMut<'_>> {
        let guard = self.0.write();
        (index < guard.len()).then_some(GlobalSlotMut { guard, index })
    }
}
#[derive(Resource)]
struct DmGlobals(GlobalSlots);

/// Counts references installed in persistent DM storage. Temporary Rust clones
/// are deliberately excluded; frame roots and list-owned values are accounted
/// for separately by their respective storage boundaries.
#[derive(Debug, Default)]
struct DmReferenceState {
    direct_entities: BTreeMap<Entity, u64>,
    lists: BTreeMap<u64, (DmList, u64)>,
    list_snapshots: BTreeMap<u64, DmListReferenceSnapshot>,
    transient_list_snapshots: BTreeMap<u64, DmListReferenceSnapshot>,
    reachable_lists: BTreeSet<u64>,
    list_entity_references: BTreeMap<Entity, u64>,
    list_references: BTreeMap<u64, u64>,
    list_dirty: Arc<DmListReferenceDirty>,
    list_roots_changed: bool,
}

#[derive(Debug, Default)]
struct DmListReferenceDirty {
    lists: Mutex<BTreeMap<u64, DmList>>,
}

#[derive(Clone, Debug)]
struct DmListReferenceSnapshot {
    revision: u64,
    entity_references: BTreeMap<Entity, u64>,
    list_references: BTreeMap<u64, u64>,
    children: Vec<DmList>,
}

fn snapshot_list_references(list: &DmList) -> DmListReferenceSnapshot {
    let mut snapshot = DmListReferenceSnapshot {
        revision: list.revision(),
        entity_references: BTreeMap::new(),
        list_references: BTreeMap::new(),
        children: Vec::new(),
    };
    fn scan(value: &DmValue, snapshot: &mut DmListReferenceSnapshot) {
        match value {
            DmValue::Entity(entity) => {
                *snapshot.entity_references.entry(*entity).or_default() += 1;
            }
            DmValue::List(list) | DmValue::AssociativeList(list) => {
                *snapshot.list_references.entry(list.identity()).or_default() += 1;
                if list.globals.is_none() && list.object.is_none() && list.savefile_dir.is_none() {
                    snapshot.children.push(list.clone());
                }
            }
            DmValue::Tuple(values) => {
                for value in values {
                    scan(value, snapshot);
                }
            }
            _ => {}
        }
    }
    for value in list.values() {
        scan(&value, &mut snapshot);
    }
    for (_, value) in list.association_entries() {
        scan(&value, &mut snapshot);
    }
    snapshot
}

fn adjust_reference_map<K: Ord + Copy>(
    destination: &mut BTreeMap<K, u64>,
    source: &BTreeMap<K, u64>,
    increment: bool,
) {
    for (key, amount) in source {
        if increment {
            *destination.entry(*key).or_default() += amount;
        } else if let Some(current) = destination.get_mut(key) {
            *current = current.saturating_sub(*amount);
            if *current == 0 {
                destination.remove(key);
            }
        }
    }
}

fn refresh_list_reference_graph(counts: &Arc<Mutex<DmReferenceState>>) {
    let mut state = counts.lock().expect("DM reference count lock poisoned");
    let dirty_lists = {
        let mut dirty = state
            .list_dirty
            .lists
            .lock()
            .expect("DM dirty-list queue lock poisoned");
        std::mem::take(&mut *dirty)
    };
    if !state.list_roots_changed && dirty_lists.is_empty() {
        return;
    }

    // Most list mutations change scalar/entity values without changing the
    // reachable list topology. Update those snapshots and aggregate counts in
    // place. Rewalking every persistent list for each refcount() made CHOMP's
    // garbage queue consume one complete world tick per entry.
    if !state.list_roots_changed {
        let mut replacements = Vec::new();
        let mut topology_changed = false;
        for (identity, list) in &dirty_lists {
            if !state.reachable_lists.contains(identity) {
                continue;
            }
            let replacement = snapshot_list_references(list);
            let previous_children = state.list_snapshots.get(identity).map(|snapshot| {
                snapshot
                    .children
                    .iter()
                    .map(DmList::identity)
                    .collect::<BTreeSet<_>>()
            });
            let replacement_children = replacement
                .children
                .iter()
                .map(DmList::identity)
                .collect::<BTreeSet<_>>();
            if previous_children.as_ref() != Some(&replacement_children) {
                topology_changed = true;
                break;
            }
            replacements.push((*identity, replacement));
        }
        if !topology_changed {
            for (identity, replacement) in replacements {
                if let Some(previous) = state.list_snapshots.insert(identity, replacement.clone()) {
                    adjust_reference_map(
                        &mut state.list_entity_references,
                        &previous.entity_references,
                        false,
                    );
                    adjust_reference_map(
                        &mut state.list_references,
                        &previous.list_references,
                        false,
                    );
                }
                adjust_reference_map(
                    &mut state.list_entity_references,
                    &replacement.entity_references,
                    true,
                );
                adjust_reference_map(
                    &mut state.list_references,
                    &replacement.list_references,
                    true,
                );
            }
            return;
        }
    }
    let old_reachable = state.reachable_lists.clone();
    let mut old_changed = BTreeMap::new();
    let mut changed = BTreeSet::new();
    let mut reachable = BTreeSet::new();
    let mut pending = state
        .lists
        .values()
        .map(|(list, _)| list.clone())
        .collect::<Vec<_>>();

    while let Some(list) = pending.pop() {
        let identity = list.identity();
        if !reachable.insert(identity) {
            continue;
        }
        let needs_refresh = state
            .list_snapshots
            .get(&identity)
            .is_none_or(|snapshot| snapshot.revision != list.revision());
        if needs_refresh {
            if let Some(previous) = state.list_snapshots.remove(&identity) {
                old_changed.insert(identity, previous);
            }
            state
                .list_snapshots
                .insert(identity, snapshot_list_references(&list));
            changed.insert(identity);
        }
        let children = state.list_snapshots[&identity].children.clone();
        for child in children {
            *child
                .reference_dirty
                .write()
                .expect("DM list reference-dirty lock poisoned") =
                Some(Arc::downgrade(&state.list_dirty));
            pending.push(child);
        }
    }

    let mut affected = old_reachable
        .symmetric_difference(&reachable)
        .copied()
        .collect::<BTreeSet<_>>();
    affected.extend(changed.iter().copied());
    for identity in affected {
        if old_reachable.contains(&identity) {
            let snapshot = old_changed
                .get(&identity)
                .cloned()
                .or_else(|| state.list_snapshots.get(&identity).cloned());
            if let Some(snapshot) = snapshot {
                adjust_reference_map(
                    &mut state.list_entity_references,
                    &snapshot.entity_references,
                    false,
                );
                adjust_reference_map(&mut state.list_references, &snapshot.list_references, false);
            }
        }
        if reachable.contains(&identity)
            && let Some(snapshot) = state.list_snapshots.get(&identity).cloned()
        {
            adjust_reference_map(
                &mut state.list_entity_references,
                &snapshot.entity_references,
                true,
            );
            adjust_reference_map(&mut state.list_references, &snapshot.list_references, true);
        }
    }
    state.reachable_lists = reachable;
    state.list_roots_changed = false;
}

#[derive(Resource, Clone, Default)]
struct DmReferenceCounts(Arc<Mutex<DmReferenceState>>);

fn adjust_persistent_value_roots(
    counts: &Arc<Mutex<DmReferenceState>>,
    previous: Option<&DmValue>,
    replacement: Option<&DmValue>,
) {
    fn attach(value: &DmValue, dirty: &Arc<DmListReferenceDirty>) {
        match value {
            DmValue::List(list) | DmValue::AssociativeList(list)
                if list.globals.is_none()
                    && list.object.is_none()
                    && list.savefile_dir.is_none() =>
            {
                *list
                    .reference_dirty
                    .write()
                    .expect("DM list reference-dirty lock poisoned") = Some(Arc::downgrade(dirty));
            }
            DmValue::Tuple(values) => {
                for value in values {
                    attach(value, dirty);
                }
            }
            _ => {}
        }
    }
    fn adjust(state: &mut DmReferenceState, value: &DmValue, increment: bool) {
        match value {
            DmValue::Entity(entity) => {
                if increment {
                    *state.direct_entities.entry(*entity).or_default() += 1;
                } else if let Some(count) = state.direct_entities.get_mut(entity) {
                    *count = count.saturating_sub(1);
                    if *count == 0 {
                        state.direct_entities.remove(entity);
                    }
                }
            }
            DmValue::List(list) | DmValue::AssociativeList(list)
                if list.globals.is_none()
                    && list.object.is_none()
                    && list.savefile_dir.is_none() =>
            {
                state.list_roots_changed = true;
                let identity = list.identity();
                if increment {
                    let entry = state
                        .lists
                        .entry(identity)
                        .or_insert_with(|| (list.clone(), 0));
                    entry.1 += 1;
                } else if let Some((_, roots)) = state.lists.get_mut(&identity) {
                    *roots = roots.saturating_sub(1);
                    if *roots == 0 {
                        state.lists.remove(&identity);
                    }
                }
            }
            DmValue::Tuple(values) => {
                for value in values {
                    adjust(state, value, increment);
                }
            }
            _ => {}
        }
    }
    if previous == replacement {
        return;
    }
    if let Some(replacement) = replacement {
        let dirty = counts
            .lock()
            .expect("DM reference count lock poisoned")
            .list_dirty
            .clone();
        attach(replacement, &dirty);
    }
    let mut state = counts.lock().expect("DM reference count lock poisoned");
    if let Some(previous) = previous {
        adjust(&mut state, previous, false);
    }
    if let Some(replacement) = replacement {
        adjust(&mut state, replacement, true);
    }
}

pub(crate) fn adjust_world_entity_reference(
    world: &World,
    previous: Option<Entity>,
    replacement: Option<Entity>,
) {
    if previous == replacement {
        return;
    }
    let Some(counts) = world
        .get_resource::<DmReferenceCounts>()
        .map(|counts| counts.0.clone())
    else {
        // Spatial helpers are also usable on a standalone Bevy `World` in
        // tooling and tests. Reference accounting is an EcsVm-owned service;
        // containment itself must not require that optional host resource.
        return;
    };
    let previous = previous.map(DmValue::Entity);
    let replacement = replacement.map(DmValue::Entity);
    adjust_persistent_value_roots(&counts, previous.as_ref(), replacement.as_ref());
}

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum EcsVmError {
    #[error("unknown procedure {0}")]
    UnknownProcedure(u32),
    #[error("unknown block {block:?} in procedure {procedure}")]
    UnknownBlock { procedure: u32, block: BlockId },
    #[error("missing MIR value {0:?}")]
    MissingValue(ValueId),
    #[error("invalid argument {0}")]
    InvalidArgument(u8),
    #[error("invalid local {0}")]
    InvalidLocal(u8),
    #[error("invalid global {0}")]
    InvalidGlobal(u32),
    #[error("invalid or deleted DM entity {0:?}")]
    InvalidEntity(Entity),
    #[error("expected an entity reference")]
    ExpectedEntity,
    #[error("expected a list reference")]
    ExpectedList,
    #[error("expected a procedure reference")]
    ExpectedProcedure,
    #[error("unknown DM type {0}")]
    UnknownType(u32),
    #[error("unknown field `{0}`")]
    UnknownField(String),
    #[error("no procedure `{name}` for DM type {type_id}")]
    UnknownVirtualProcedure { type_id: u32, name: String },
    #[error("no parent procedure `{name}` from procedure {procedure}")]
    UnknownParentProcedure { procedure: u32, name: String },
    #[error("expected number")]
    ExpectedNumber,
    #[error("division by zero")]
    DivisionByZero,
    #[error("unsupported MIR operation: {0}")]
    Unsupported(String),
    /// A DM-level runtime error. BYOND aborts the currently executing proc
    /// and supplies null to its caller; it does not fail the entire fiber.
    #[error("DM runtime error: {0}")]
    DmRuntime(String),
    #[error("execution budget exhausted")]
    BudgetExhausted,
    #[error("uncaught DM exception: {0:?}")]
    UncaughtThrow(DmValue),
    #[error("tuple element {index} is out of bounds (length {length})")]
    InvalidTupleElement { index: u16, length: usize },
    #[error("native procedure `{name}` failed: {message}")]
    Native { name: String, message: String },
    #[error("savefile operation failed: {0}")]
    Savefile(String),
}

/// A deliberately small first backend: fibers and runtime state live in Bevy's
/// `World`, while verified MIR remains the executable program representation.
pub struct EcsVm {
    world: World,
    /// Fibers which may become runnable without scanning every DM entity in
    /// the ECS world. Sleeping fibers remain queued and are reconsidered on
    /// the next scheduler tick.
    ready_fibers: VecDeque<Entity>,
    background_failures: VecDeque<String>,
    runtime_errors: VecDeque<String>,
    module: mir::Module,
    native_string_ids: BTreeMap<String, u32>,
    prepared_procedures: Vec<Arc<mir::Procedure>>,
    /// Verified once per module instead of rescanning every instruction on
    /// every invocation merely to decide whether the frame needs a live DM
    /// `args` list.
    procedure_live_args: Vec<bool>,
    /// Optional Cranelift tier for procedures proven pure and non-suspending.
    /// The compiled module owns its executable memory for the VM lifetime.
    native_tier: rustydream_jit::CompiledModule,
    native_atomic_enabled: bool,
    native_direct_enabled: bool,
    native_regions_enabled: bool,
    /// Complete procedure state machines are the unconditional production
    /// execution tier. This flag remains mutable only for explicit MIR-oracle
    /// tests which construct a non-production VM.
    native_full_enabled: bool,
    native_region_min_instructions: usize,
    instruction_budget: usize,
    scheduler_quantum: usize,
    /// Maximum wall time spent draining runnable fibers before yielding back
    /// to the host. Exhausting this slice does not advance DM time.
    scheduler_wall_slice: Duration,
    scheduler_tick_duration: Duration,
    scheduler_tick_accounting: bool,
    scheduler_cpu_elapsed: Duration,
    scheduler_host_maintenance_elapsed: Duration,
    scheduler_active_started: Option<Instant>,
    execution_timeout: Option<Duration>,
    active_deadline: Option<Instant>,
    active_scheduler_deadline: Option<Instant>,
    progress_interval: Option<usize>,
    executed_instructions: usize,
    lifetime_mir_instructions: u64,
    lifetime_native_safepoints: u64,
    profile_interval: Option<usize>,
    profile_accumulate: bool,
    profile_samples: Vec<u64>,
    profile_invocations: Vec<u64>,
    profile_locations: BTreeMap<(u32, usize, usize), u64>,
    native_host_requests: BTreeMap<String, u64>,
    native_intrinsic_counts: [u64; rustydream_jit::NATIVE_RUNTIME_HELPER_COUNT],
    ordinary_effectful_invocations: u64,
    ordinary_resume_allocations: u64,
    native_continuation_allocations: u64,
    /// Immutable `initial(type.field)` results keyed by resolved type and the
    /// module's native string id. This bypasses repeated DmValue/string
    /// materialization in the hottest typed intrinsic.
    native_initial_field_cache: RefCell<HashMap<(u32, u32), DmValue>>,
    /// Verified TupleElement destinations grouped by their producer. Runtime
    /// multi-result intrinsics use this immutable layout instead of rescanning
    /// and allocating from the MIR block on every execution.
    native_tuple_projection_layouts: HashMap<(u32, u32, u32), Vec<(ValueId, u16)>>,
    runtime: Arc<dyn GeneratedRuntime>,
    random_state: u64,
    dm_world: Option<Entity>,
    world_params: DmList,
    /// Shared only by procedures whose verified MIR cannot observe `args` or
    /// any argument slot. This avoids constructing a lock-backed list for the
    /// overwhelmingly common fixed-argument helper call.
    empty_args_list: DmList,
    global_vars: DmList,
    global_revision: Arc<AtomicU64>,
    native_global_revision: u64,
    native_global_payloads: Vec<f64>,
    native_global_tags: Vec<u8>,
    savefile_root: PathBuf,
    savefile_backings: BTreeMap<String, Weak<Mutex<Savefile>>>,
    next_temporary_savefile: u64,
    atom_type: Option<u32>,
    next_prompt_id: u32,
    pending_prompts: BTreeMap<u32, (Entity, Option<ValueId>)>,
    /// Interface controls known to have been created for each client. BYOND's
    /// client normally answers winexists/winget asynchronously; retaining the
    /// mutations we emitted lets headless clients and server-owned browser
    /// controls provide the same synchronous DM-visible answers.
    interface_controls: BTreeMap<Entity, BTreeMap<String, DmControlState>>,
    interface_template_controls: BTreeMap<String, DmControlState>,
    initial_reference_fields: BTreeMap<u32, Arc<Vec<String>>>,
    native_type_cache: BTreeMap<&'static str, rustydream_native_core::ResolvedTypeQuery>,
    native_proc_cache: BTreeMap<(u32, &'static str, usize), Option<u32>>,
    native_parent_proc_cache: BTreeMap<(u32, u32, &'static str), Option<u32>>,
    /// Guarded call-site cache shared by MIR and native semantic helpers. The
    /// generated runtime is immutable for a VM epoch; replacing it bumps the
    /// epoch and makes every older entry miss without unsafe stale targets.
    semantic_lookup_epoch: u64,
    semantic_proc_cache: inline_cache::InlineCache<(u32, u32, usize), Option<u32>, 131072>,
    semantic_field_cache:
        RefCell<inline_cache::InlineCache<(u32, u32), CachedFieldResolution, 131072>>,
    /// Lazily materialized DM `vars`, `verbs`, and builtin-list facades.
    /// Most world entities never observe these identities, so keeping this
    /// outside ECS avoids a per-entity component allocation.
    object_vars: RefCell<HashMap<Entity, DmObjectVars>>,
    /// VM-owned handles for lists currently visible to native continuations.
    /// Native code only transports identity; all mutations remain in the
    /// canonical DM list implementation.
    native_list_handles: RefCell<HashMap<u64, DmList>>,
    /// Host-only values transported through full native continuations. The
    /// native tier can preserve these identities but never inspect payloads.
    native_value_handles: RefCell<HashMap<u64, DmValue>>,
    next_native_value_handle: Cell<u64>,
    /// Full root tracing is bounded but not free. Scheduler ticks amortize it
    /// across short world-thread calls; explicit synchronous invokes still
    /// force collection before returning to their caller.
    native_handle_reclaim_countdown: usize,
    /// Coalesced one-tick lattice overlay updates. CHOMP's exact implementation
    /// uses `spawn(1)` for each lattice and each neighboring lattice; keeping
    /// the equivalent deferred work as entity ids avoids allocating hundreds
    /// of thousands of full MIR fiber entities during map initialization.
    deferred_lattice_overlays: BTreeMap<u64, BTreeSet<Entity>>,
    /// Entities with a non-empty animation queue. Keeping this index avoids
    /// polling every ECS entity twice at each DM tick.
    animated_entities: BTreeSet<Entity>,
    world_dimensions: [u32; 3],
}

fn parse_interface_parameters(parameters: &str) -> BTreeMap<String, String> {
    parameters
        .split([';', '&'])
        .filter_map(|assignment| {
            let (key, value) = assignment.trim().split_once('=')?;
            let key = form_url_decode(key.trim());
            (!key.is_empty()).then(|| (key, form_url_decode(value.trim())))
        })
        .collect()
}

fn form_url_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => decoded.push(b' '),
            b'%' if index + 2 < bytes.len() => {
                let hex = &value[index + 1..index + 3];
                if let Ok(byte) = u8::from_str_radix(hex, 16) {
                    decoded.push(byte);
                    index += 2;
                } else {
                    decoded.push(bytes[index]);
                }
            }
            byte => decoded.push(byte),
        }
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

fn parse_dmf_controls(interface: &str) -> BTreeMap<String, DmControlState> {
    fn quoted_name(line: &str, prefix: &str) -> Option<String> {
        line.strip_prefix(prefix)?
            .trim()
            .strip_prefix('"')?
            .split_once('"')
            .map(|(name, _)| name.to_owned())
    }
    fn finish(
        controls: &mut BTreeMap<String, DmControlState>,
        window: Option<&str>,
        id: Option<String>,
        mut state: DmControlState,
    ) {
        let Some(id) = id else { return };
        if state.kind.is_empty()
            && let Some(kind) = state.properties.get("type")
        {
            state.kind = kind.to_ascii_uppercase();
        }
        controls.insert(id.clone(), state.clone());
        if let Some(window) = window
            && id != window
        {
            controls.insert(format!("{window}.{id}"), state);
        }
    }

    let mut controls = BTreeMap::new();
    let mut window = None;
    let mut current = None;
    let mut state = DmControlState::default();
    for raw_line in interface.lines() {
        let line = raw_line.trim();
        if let Some(name) = quoted_name(line, "window") {
            finish(&mut controls, window.as_deref(), current.take(), state);
            state = DmControlState::default();
            window = Some(name);
            continue;
        }
        if let Some(name) = quoted_name(line, "elem") {
            finish(
                &mut controls,
                window.as_deref(),
                current.replace(name),
                state,
            );
            state = DmControlState::default();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if current.is_none() {
            continue;
        }
        let key = key.trim().to_ascii_lowercase();
        let value = value
            .split("//")
            .next()
            .unwrap_or_default()
            .trim()
            .trim_matches('"')
            .to_owned();
        if key == "type" {
            state.kind = value.to_ascii_uppercase();
        }
        state.properties.insert(key, value);
    }
    finish(&mut controls, window.as_deref(), current, state);
    controls
}

struct FullNativeRuntimeContext {
    vm: *mut EcsVm,
    frame: *mut ExecutionFrame,
    error: Option<EcsVmError>,
    yielded: bool,
    ordinary_captures: Vec<OrdinaryNativeActivation>,
    effect: Option<OperationEffect>,
}

unsafe fn service_full_native_runtime_intrinsic_typed<const HELPER: usize>(
    context: *mut std::ffi::c_void,
    block: u32,
    block_index: u32,
    instruction: u32,
    slots: *mut f64,
    tags: *mut u8,
    fuel: *mut usize,
    state_pointer: *mut u32,
    dirty_pointer: *mut u8,
) -> u8 {
    let context = unsafe { &mut *(context.cast::<FullNativeRuntimeContext>()) };
    let vm = unsafe { &mut *context.vm };
    if vm.profile_interval.is_some() {
        vm.native_intrinsic_counts[HELPER] = vm.native_intrinsic_counts[HELPER].saturating_add(1);
    }
    let frame = unsafe { &mut *context.frame };
    let procedure = frame.procedure.id;
    if HELPER == rustydream_jit::NATIVE_HELPER_ORDINARY_CAPTURE_SAFEPOINT {
        let procedure = block_index;
        let source = BlockId(block);
        let instruction = (instruction != u32::MAX).then_some(instruction as usize);
        let liveness_instruction =
            instruction.map(|instruction| instruction & !rustydream_jit::ORDINARY_AFTER_CALL_BIT);
        let Some(live) =
            vm.native_tier
                .suspension_live_values(procedure, source, liveness_instruction)
        else {
            context.error = Some(EcsVmError::Unsupported(format!(
                "ordinary safepoint liveness is missing for procedure {procedure} block {block} instruction {instruction:?}"
            )));
            return 1;
        };
        let captured = live
            .into_iter()
            .map(|value| {
                unsafe { vm.full_native_runtime_value(frame, slots, tags, value) }
                    .map(|captured| (value, captured))
            })
            .collect::<Result<Vec<_>, _>>();
        let captured = match captured {
            Ok(captured) => captured,
            Err(error) => {
                context.error = Some(error);
                return 1;
            }
        };
        let Some((value_slot_count, local_slot_base, local_count, argument_slot_base)) =
            vm.native_tier.ordinary_activation_layout(procedure)
        else {
            context.error = Some(EcsVmError::Unsupported(format!(
                "ordinary activation layout is missing for procedure {procedure}"
            )));
            return 1;
        };
        let generated = match vm.prepared_procedure(procedure) {
            Ok(generated) => generated,
            Err(error) => {
                context.error = Some(error);
                return 1;
            }
        };
        let Some(source_index) = generated
            .blocks
            .iter()
            .position(|candidate| candidate.id == source)
        else {
            context.error = Some(EcsVmError::Unsupported(format!(
                "ordinary safepoint source block {block} is invalid for procedure {procedure}"
            )));
            return 1;
        };
        let mut locals = Vec::with_capacity(local_count);
        for local in 0..local_count {
            let value = rustydream_jit::decode_native_value(
                unsafe { *slots.add(local_slot_base + local) },
                unsafe { *tags.add(local_slot_base + local) },
            )
            .and_then(|value| vm.materialize_native_value(value).ok());
            let Some(value) = value else {
                context.error = Some(EcsVmError::Unsupported(format!(
                    "ordinary local {local} is not transportable at suspension"
                )));
                return 1;
            };
            locals.push(value);
        }
        let mut arguments = Vec::with_capacity(usize::from(generated.argument_count));
        for argument in 0..usize::from(generated.argument_count) {
            let value = rustydream_jit::decode_native_value(
                unsafe { *slots.add(argument_slot_base + argument) },
                unsafe { *tags.add(argument_slot_base + argument) },
            )
            .and_then(|value| vm.materialize_native_value(value).ok());
            let Some(value) = value else {
                context.error = Some(EcsVmError::Unsupported(format!(
                    "ordinary argument {argument} is not transportable at suspension"
                )));
                return 1;
            };
            arguments.push(value);
        }
        let mut spills = ValueSlots(vec![None; value_slot_count]);
        for (value, captured) in captured {
            spills.insert(value, captured);
        }
        let _ = source_index;
        context.ordinary_captures.push(OrdinaryNativeActivation {
            procedure_id: procedure,
            arguments,
            block,
            instruction,
            spills,
            locals,
        });
        context.yielded = true;
        return 2;
    }
    let state = unsafe { *state_pointer };
    if HELPER == rustydream_jit::NATIVE_HELPER_DIRECT_CREATE_LIST {
        let Some((inputs, result)) = vm.native_tier.full_resolved_create_list(procedure, state)
        else {
            context.error = Some(EcsVmError::Unsupported(format!(
                "resolved list creation metadata is missing for procedure {procedure} state {state}"
            )));
            return 1;
        };
        let values = match inputs
            .into_iter()
            .map(|value| unsafe {
                vm.full_native_runtime_value(frame, slots, tags, ValueId(value as u32))
            })
            .collect::<Result<Vec<_>, _>>()
        {
            Ok(values) => values,
            Err(error) => {
                context.error = Some(error);
                return 1;
            }
        };
        let value = DmValue::list(values);
        let native = vm.full_native_transport_value(&value);
        let (payload, tag) = rustydream_jit::encode_native_value(native);
        unsafe {
            *slots.add(result) = payload;
            *tags.add(result) = tag;
            *dirty_pointer.add(result) = 1;
        }
        let result = ValueId(result as u32);
        frame.values.insert(result, value.clone());
        frame.full_native_canonical_spills.insert(result, value);
        return if unsafe {
            vm.native_tier.complete_runtime_instruction_raw(
                procedure,
                state,
                state_pointer,
                dirty_pointer,
                fuel,
            )
        } {
            0
        } else {
            1
        };
    }
    if HELPER == rustydream_jit::NATIVE_HELPER_DIRECT_CREATE_ASSOC_LIST {
        let Some((inputs, result)) = vm
            .native_tier
            .full_resolved_associative_list(procedure, state)
        else {
            context.error = Some(EcsVmError::Unsupported(format!(
                "resolved associative-list metadata is missing for procedure {procedure} state {state}"
            )));
            return 1;
        };
        let values = match inputs
            .into_iter()
            .map(|value| unsafe {
                vm.full_native_runtime_value(frame, slots, tags, ValueId(value as u32))
            })
            .collect::<Result<Vec<_>, _>>()
        {
            Ok(values) => values,
            Err(error) => {
                context.error = Some(error);
                return 1;
            }
        };
        let pairs = values
            .chunks_exact(2)
            .map(|pair| (pair[0].clone(), pair[1].clone()))
            .collect();
        let value = DmValue::list_literal(pairs);
        let block = vm
            .native_tier
            .full_runtime_position(procedure, state)
            .map(|request| request.block)
            .unwrap_or(block);
        unsafe {
            vm.publish_full_native_single_output(
                frame,
                procedure,
                block,
                result,
                value,
                slots,
                tags,
                dirty_pointer,
            );
        }
        return if unsafe {
            vm.native_tier.complete_runtime_instruction_raw(
                procedure,
                state,
                state_pointer,
                dirty_pointer,
                fuel,
            )
        } {
            0
        } else {
            1
        };
    }
    if HELPER == rustydream_jit::NATIVE_HELPER_DIRECT_STORE_REFERENCE {
        let Some((kind, payload, inputs)) = vm
            .native_tier
            .full_resolved_reference_store(procedure, state)
        else {
            context.error = Some(EcsVmError::Unsupported(format!(
                "resolved reference-store metadata is missing for procedure {procedure} state {state}"
            )));
            return 1;
        };
        let inputs = inputs
            .into_iter()
            .map(|value| ValueId(value as u32))
            .collect::<Vec<_>>();
        let value = match inputs.last().copied() {
            Some(value) => match unsafe { vm.full_native_runtime_value(frame, slots, tags, value) }
            {
                Ok(value) => value,
                Err(error) => {
                    context.error = Some(error);
                    return 1;
                }
            },
            None => DmValue::Null,
        };
        let mut cursor = 0;
        match unsafe {
            vm.full_native_runtime_store_reference(
                frame,
                slots,
                tags,
                kind,
                payload,
                &inputs,
                &mut cursor,
                value,
            )
        } {
            Ok(true) => {}
            Ok(false) => {
                context.error = Some(EcsVmError::Unsupported(format!(
                    "resolved reference store kind {kind} requires unsupported frame reconstruction"
                )));
                return 1;
            }
            Err(error) => {
                context.error = Some(error);
                return 1;
            }
        }
        return if unsafe {
            vm.native_tier.complete_runtime_instruction_raw(
                procedure,
                state,
                state_pointer,
                dirty_pointer,
                fuel,
            )
        } {
            0
        } else {
            1
        };
    }
    if HELPER == rustydream_jit::NATIVE_HELPER_DIRECT_APPEND_REFERENCE {
        let Some((kind, payload, inputs)) = vm
            .native_tier
            .full_resolved_reference_append(procedure, state)
        else {
            context.error = Some(EcsVmError::Unsupported(format!(
                "resolved reference-append metadata is missing for procedure {procedure} state {state}"
            )));
            return 1;
        };
        let inputs = inputs
            .into_iter()
            .map(|value| ValueId(value as u32))
            .collect::<Vec<_>>();
        let value = match inputs.last().copied() {
            Some(value) => match unsafe { vm.full_native_runtime_value(frame, slots, tags, value) }
            {
                Ok(value) => value,
                Err(error) => {
                    context.error = Some(error);
                    return 1;
                }
            },
            None => DmValue::Null,
        };
        let mut cursor = 0;
        let current = match unsafe {
            vm.full_native_runtime_reference_value(
                frame,
                slots,
                tags,
                kind,
                payload,
                &inputs,
                &mut cursor,
                false,
            )
        } {
            Ok(value) => value,
            Err(error) => {
                context.error = Some(error);
                return 1;
            }
        };
        if let DmValue::List(list) | DmValue::AssociativeList(list) = &current {
            let result = match &value {
                DmValue::List(rhs) | DmValue::AssociativeList(rhs) => {
                    let associations = rhs.association_entries();
                    rhs.values().into_iter().try_for_each(|item| {
                        if let Some((_, associated)) =
                            associations.iter().find(|(key, _)| key == &item)
                        {
                            list.set(item, associated.clone())
                        } else {
                            list.push(item)
                        }
                    })
                }
                value => list.push(value.clone()),
            };
            if let Err(error) = result {
                context.error = Some(error);
                return 1;
            }
        } else {
            let combined = if matches!(current, DmValue::Null) {
                value
            } else {
                match binary(BinaryOperation::Add, current.clone(), value.clone()) {
                    Ok(value) => value,
                    Err(error) => {
                        context.error = Some(EcsVmError::Unsupported(format!(
                            "resolved AppendNoPush target=({kind}, {payload:?}) current={current:?} rhs={value:?}: {error}"
                        )));
                        return 1;
                    }
                }
            };
            let mut cursor = 0;
            match unsafe {
                vm.full_native_runtime_store_reference(
                    frame,
                    slots,
                    tags,
                    kind,
                    payload,
                    &inputs,
                    &mut cursor,
                    combined,
                )
            } {
                Ok(true) => {}
                Ok(false) => {
                    context.error = Some(EcsVmError::Unsupported(format!(
                        "resolved append reference kind {kind} is not writable"
                    )));
                    return 1;
                }
                Err(error) => {
                    context.error = Some(error);
                    return 1;
                }
            }
        }
        return if unsafe {
            vm.native_tier.complete_runtime_instruction_raw(
                procedure,
                state,
                state_pointer,
                dirty_pointer,
                fuel,
            )
        } {
            0
        } else {
            1
        };
    }
    if HELPER == rustydream_jit::NATIVE_HELPER_DIRECT_GLOBAL_VARS {
        let Some(result) = vm.native_tier.full_resolved_global_vars(procedure, state) else {
            context.error = Some(EcsVmError::Unsupported(format!(
                "resolved global-vars metadata is missing for procedure {procedure} state {state}"
            )));
            return 1;
        };
        let value = DmValue::AssociativeList(vm.global_vars.clone());
        let block = vm
            .native_tier
            .full_runtime_position(procedure, state)
            .map(|request| request.block)
            .unwrap_or(block);
        unsafe {
            vm.publish_full_native_single_output(
                frame,
                procedure,
                block,
                result,
                value,
                slots,
                tags,
                dirty_pointer,
            );
        }
        return if unsafe {
            vm.native_tier.complete_runtime_instruction_raw(
                procedure,
                state,
                state_pointer,
                dirty_pointer,
                fuel,
            )
        } {
            0
        } else {
            1
        };
    }
    if HELPER == rustydream_jit::NATIVE_HELPER_DIRECT_PICK {
        let Some((inputs, result)) = vm.native_tier.full_resolved_pick(procedure, state) else {
            context.error = Some(EcsVmError::Unsupported(format!(
                "resolved pick metadata is missing for procedure {procedure} state {state}"
            )));
            return 1;
        };
        vm.random_state = vm.random_state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut random = vm.random_state;
        random = (random ^ (random >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        random = (random ^ (random >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        random ^= random >> 31;
        let value = if inputs.len() == 1 {
            let choice = match unsafe {
                vm.full_native_runtime_value(frame, slots, tags, ValueId(inputs[0] as u32))
            } {
                Ok(value) => value,
                Err(error) => {
                    context.error = Some(error);
                    return 1;
                }
            };
            match choice {
                DmValue::List(list) | DmValue::AssociativeList(list) => {
                    let length = list.len();
                    if length == 0 {
                        context.error =
                            Some(EcsVmError::Unsupported("pick() from empty list".into()));
                        return 1;
                    }
                    list.get(&DmValue::Number(((random as usize) % length + 1) as f64))
                }
                choice => choice,
            }
        } else {
            let selected = inputs[(random as usize) % inputs.len()];
            match unsafe {
                vm.full_native_runtime_value(frame, slots, tags, ValueId(selected as u32))
            } {
                Ok(value) => value,
                Err(error) => {
                    context.error = Some(error);
                    return 1;
                }
            }
        };
        let block = vm
            .native_tier
            .full_runtime_position(procedure, state)
            .map(|request| request.block)
            .unwrap_or(block);
        unsafe {
            vm.publish_full_native_single_output(
                frame,
                procedure,
                block,
                result,
                value,
                slots,
                tags,
                dirty_pointer,
            );
        }
        return if unsafe {
            vm.native_tier.complete_runtime_instruction_raw(
                procedure,
                state,
                state_pointer,
                dirty_pointer,
                fuel,
            )
        } {
            0
        } else {
            1
        };
    }
    if HELPER == rustydream_jit::NATIVE_HELPER_DIRECT_DEREFERENCE_INDEX {
        let Some((inputs, result)) = vm
            .native_tier
            .full_resolved_index_dereference(procedure, state)
        else {
            context.error = Some(EcsVmError::Unsupported(format!(
                "resolved index-dereference metadata is missing for procedure {procedure} state {state}"
            )));
            return 1;
        };
        let decode = |slot: usize| unsafe {
            vm.full_native_runtime_value(frame, slots, tags, ValueId(slot as u32))
        };
        let (owner, key) = match (decode(inputs[0]), decode(inputs[1])) {
            (Ok(owner), Ok(key)) => (owner, key),
            (Err(error), _) | (_, Err(error)) => {
                context.error = Some(error);
                return 1;
            }
        };
        let value = match owner {
            DmValue::List(list) | DmValue::AssociativeList(list) => list.get(&key),
            DmValue::String(text) | DmValue::TypePath(text) => {
                let index = match key {
                    DmValue::Number(value)
                        if value.is_finite() && value.fract() == 0.0 && value >= 1.0 =>
                    {
                        value as usize
                    }
                    _ => 0,
                };
                if index == 0 {
                    DmValue::Null
                } else {
                    text.chars()
                        .nth(index - 1)
                        .map(|character| DmValue::String(character.to_string()))
                        .unwrap_or(DmValue::Null)
                }
            }
            DmValue::Null => DmValue::Null,
            other => {
                context.error = Some(EcsVmError::Unsupported(format!(
                    "resolved DereferenceIndex on {other:?}"
                )));
                return 1;
            }
        };
        let block = vm
            .native_tier
            .full_runtime_position(procedure, state)
            .map(|request| request.block)
            .unwrap_or(block);
        unsafe {
            vm.publish_full_native_single_output(
                frame,
                procedure,
                block,
                result,
                value,
                slots,
                tags,
                dirty_pointer,
            );
        }
        return if unsafe {
            vm.native_tier.complete_runtime_instruction_raw(
                procedure,
                state,
                state_pointer,
                dirty_pointer,
                fuel,
            )
        } {
            0
        } else {
            1
        };
    }
    if HELPER == rustydream_jit::NATIVE_HELPER_ORDINARY_FORMAT_STRING {
        let template = block as usize;
        let input_base = block_index as usize;
        let result = (instruction & 0x000f_ffff) as usize;
        let count = (instruction >> 20) as usize;
        let Some(template) = vm.module.strings.get(template).cloned() else {
            context.error = Some(EcsVmError::Unsupported(format!(
                "ordinary format string template {template} is invalid"
            )));
            return 1;
        };
        let mut values = Vec::with_capacity(count);
        for offset in 0..count {
            let value = rustydream_jit::decode_native_value(
                unsafe { *slots.add(input_base + offset) },
                unsafe { *tags.add(input_base + offset) },
            )
            .and_then(|value| vm.materialize_native_value(value).ok());
            let Some(value) = value else {
                context.error = Some(EcsVmError::Unsupported(format!(
                    "ordinary format string operand {offset} is not transportable"
                )));
                return 1;
            };
            values.push(value);
        }
        let value = match format_dm_string(
            &template,
            &values,
            |value| vm.stringify(value),
            |value| vm.reference_string(value),
        ) {
            Ok(value) => DmValue::String(value),
            Err(error) => {
                context.error = Some(error);
                return 1;
            }
        };
        let (payload, tag) =
            rustydream_jit::encode_native_value(vm.full_native_transport_value(&value));
        unsafe {
            *slots.add(result) = payload;
            *tags.add(result) = tag;
        }
        return 0;
    }
    if HELPER == rustydream_jit::NATIVE_HELPER_DIRECT_LOAD_LOCAL {
        let Some((local, result)) = vm.native_tier.full_resolved_local_load(procedure, state)
        else {
            context.error = Some(EcsVmError::Unsupported(format!(
                "resolved local-load metadata is missing for procedure {procedure} state {state}"
            )));
            return 1;
        };
        let Some(local_slot) = vm.native_tier.full_local_slot_index(procedure, local) else {
            context.error = Some(EcsVmError::InvalidLocal(local as u8));
            return 1;
        };
        // This helper is selected only for address-exposed locals (ordinary
        // frame-private locals are lowered directly). Reference operations
        // mutate the canonical frame, so it must win over a resident mirror
        // which may predate a suspension or semantic callback.
        let value = frame.locals.get(local).cloned().or_else(|| {
            rustydream_jit::decode_native_value(unsafe { *slots.add(local_slot) }, unsafe {
                *tags.add(local_slot)
            })
            .and_then(|value| vm.materialize_native_value(value).ok())
        });
        let Some(value) = value else {
            context.error = Some(EcsVmError::InvalidLocal(local as u8));
            return 1;
        };
        let (payload, tag) =
            rustydream_jit::encode_native_value(vm.full_native_transport_value(&value));
        unsafe {
            *slots.add(result) = payload;
            *tags.add(result) = tag;
            *dirty_pointer.add(result) = 1;
        }
        let result_id = ValueId(result as u32);
        frame.values.insert(result_id, value.clone());
        frame.full_native_canonical_spills.insert(result_id, value);
        return if unsafe {
            vm.native_tier.complete_runtime_instruction_raw(
                procedure,
                state,
                state_pointer,
                dirty_pointer,
                fuel,
            )
        } {
            0
        } else {
            1
        };
    }
    if HELPER == rustydream_jit::NATIVE_HELPER_DIRECT_STORE_LOCAL {
        let Some((local, source)) = vm.native_tier.full_resolved_local_store(procedure, state)
        else {
            context.error = Some(EcsVmError::Unsupported(format!(
                "resolved local-store metadata is missing for procedure {procedure} state {state}"
            )));
            return 1;
        };
        let value = match unsafe {
            vm.full_native_runtime_value(frame, slots, tags, ValueId(source as u32))
        } {
            Ok(value) => value,
            Err(error) => {
                context.error = Some(error);
                return 1;
            }
        };
        let Some(destination) = frame.locals.get_mut(local) else {
            context.error = Some(EcsVmError::InvalidLocal(local as u8));
            return 1;
        };
        *destination = value.clone();
        let Some(local_slot) = vm.native_tier.full_local_slot_index(procedure, local) else {
            context.error = Some(EcsVmError::InvalidLocal(local as u8));
            return 1;
        };
        let (payload, tag) =
            rustydream_jit::encode_native_value(vm.full_native_transport_value(&value));
        unsafe {
            *slots.add(local_slot) = payload;
            *tags.add(local_slot) = tag;
        }
        return if unsafe {
            vm.native_tier.complete_runtime_instruction_raw(
                procedure,
                state,
                state_pointer,
                dirty_pointer,
                fuel,
            )
        } {
            0
        } else {
            1
        };
    }
    if HELPER == rustydream_jit::NATIVE_HELPER_DIRECT_CREATE_OBJECT {
        let Some((inputs, result, argument_type, output_count)) =
            vm.native_tier.full_resolved_create_object(procedure, state)
        else {
            context.error = Some(EcsVmError::Unsupported(format!(
                "resolved object construction metadata is missing for procedure {procedure} state {state}"
            )));
            return 1;
        };
        let items = match inputs
            .into_iter()
            .map(|value| unsafe {
                vm.full_native_runtime_value(frame, slots, tags, ValueId(value as u32))
            })
            .collect::<Result<Vec<_>, _>>()
        {
            Ok(values) => values,
            Err(error) => {
                context.error = Some(error);
                return 1;
            }
        };
        match vm.execute_create_object(items, argument_type, output_count) {
            Ok(OperationEffect::Value(Some(value))) => {
                let DmValue::Tuple(mut values) = value else {
                    context.error = Some(EcsVmError::Unsupported(
                        "resolved object construction omitted its output tuple".into(),
                    ));
                    return 1;
                };
                if values.len() != 1 {
                    context.error = Some(EcsVmError::Unsupported(format!(
                        "resolved object construction returned {} outputs",
                        values.len()
                    )));
                    return 1;
                }
                let value = values.pop().unwrap();
                let block = vm
                    .native_tier
                    .full_runtime_position(procedure, state)
                    .map(|request| request.block)
                    .unwrap_or(block);
                unsafe {
                    vm.publish_full_native_single_output(
                        frame,
                        procedure,
                        block,
                        result,
                        value,
                        slots,
                        tags,
                        dirty_pointer,
                    );
                }
                return if unsafe {
                    vm.native_tier.complete_runtime_instruction_raw(
                        procedure,
                        state,
                        state_pointer,
                        dirty_pointer,
                        fuel,
                    )
                } {
                    0
                } else {
                    1
                };
            }
            Ok(effect @ OperationEffect::Call(_)) => {
                context.effect = Some(effect);
                return 1;
            }
            Ok(_) => {
                context.error = Some(EcsVmError::Unsupported(
                    "resolved object construction returned a non-call/non-value effect".into(),
                ));
                return 1;
            }
            Err(error) => {
                context.error = Some(error);
                return 1;
            }
        }
    }
    if HELPER == rustydream_jit::NATIVE_HELPER_DIRECT_INITIAL_FIELD {
        let Some((owner_slot, name_slot, result)) =
            vm.native_tier.full_resolved_initial_field(procedure, state)
        else {
            context.error = Some(EcsVmError::Unsupported(format!(
                "resolved initial-field metadata is missing for procedure {procedure} state {state}"
            )));
            return 1;
        };
        let packed = |slot: Option<usize>| {
            slot.and_then(|slot| unsafe {
                rustydream_jit::decode_native_value(*slots.add(slot), *tags.add(slot))
            })
        };
        let owner = packed(owner_slot);
        let name = packed(name_slot);
        let type_id = match owner {
            Some(rustydream_jit::NativeValue::Type(type_id)) => Ok(type_id),
            Some(rustydream_jit::NativeValue::Entity(bits)) => {
                runtime::entity_type(&vm.world, Entity::from_bits(bits))
            }
            Some(rustydream_jit::NativeValue::Null) | None => frame
                .source
                .map(|entity| runtime::entity_type(&vm.world, entity))
                .transpose()
                .and_then(|value| value.ok_or(EcsVmError::ExpectedEntity)),
            Some(value) => Err(EcsVmError::Unsupported(format!(
                "initial({value:?}) requires an object or type path"
            ))),
        };
        let value = match (type_id, name) {
            (Ok(type_id), Some(rustydream_jit::NativeValue::String(name_id))) => {
                if let Some(value) = vm
                    .native_initial_field_cache
                    .borrow()
                    .get(&(type_id, name_id))
                    .cloned()
                {
                    Ok(value)
                } else {
                    let name = vm.module.strings.get(name_id as usize).ok_or_else(|| {
                        EcsVmError::UnknownField(format!("initial() string id {name_id}"))
                    });
                    name.map(|name| {
                        let value = vm
                            .runtime
                            .initial_field(type_id, name)
                            .unwrap_or(DmValue::Null);
                        vm.native_initial_field_cache
                            .borrow_mut()
                            .insert((type_id, name_id), value.clone());
                        value
                    })
                }
            }
            (Err(error), _) => Err(error),
            (_, _) => Err(EcsVmError::UnknownField("initial() field name".into())),
        };
        let value = match value {
            Ok(value) => value,
            Err(error) => {
                context.error = Some(error);
                return 1;
            }
        };
        let tuple = DmValue::Tuple(vec![value.clone()]);
        let (payload, tag) =
            rustydream_jit::encode_native_value(vm.full_native_transport_value(&tuple));
        unsafe {
            *slots.add(result) = payload;
            *tags.add(result) = tag;
        }
        let result_id = ValueId(result as u32);
        frame.values.insert(result_id, tuple.clone());
        frame.full_native_canonical_spills.insert(result_id, tuple);
        if let Some(request) = vm.native_tier.full_runtime_position(procedure, state) {
            let projections = vm
                .native_tuple_projection_layouts
                .get(&(procedure, request.block, result as u32))
                .cloned()
                .unwrap_or_default();
            for (projected, index) in projections {
                if index != 0 {
                    continue;
                }
                let (payload, tag) =
                    rustydream_jit::encode_native_value(vm.full_native_transport_value(&value));
                unsafe {
                    *slots.add(projected.0 as usize) = payload;
                    *tags.add(projected.0 as usize) = tag;
                    *dirty_pointer.add(projected.0 as usize) = 2;
                }
                frame.values.insert(projected, value.clone());
                frame
                    .full_native_canonical_spills
                    .insert(projected, value.clone());
            }
        }
        return if unsafe {
            vm.native_tier.complete_runtime_instruction_raw(
                procedure,
                state,
                state_pointer,
                dirty_pointer,
                fuel,
            )
        } {
            0
        } else {
            1
        };
    }
    if HELPER == rustydream_jit::NATIVE_HELPER_DIRECT_DEREFERENCE_FIELD {
        let Some((kind, payload, name_id, inputs, result, result_block)) =
            vm.native_tier.full_resolved_dereference(procedure, state)
        else {
            context.error = Some(EcsVmError::Unsupported(format!(
                "resolved field dereference metadata is missing for procedure {procedure} state {state}"
            )));
            return 1;
        };
        let inputs = inputs
            .into_iter()
            .map(|value| ValueId(value as u32))
            .collect::<Vec<_>>();
        let mut cursor = 0;
        let owner = match unsafe {
            vm.full_native_runtime_reference_value(
                frame,
                slots,
                tags,
                kind,
                payload,
                &inputs,
                &mut cursor,
                false,
            )
        } {
            Ok(owner) => owner,
            Err(error) => {
                context.error = Some(error);
                return 1;
            }
        };
        let Some(name) = vm.module.strings.get(name_id as usize).cloned() else {
            context.error = Some(EcsVmError::UnknownField(format!("string#{name_id}")));
            return 1;
        };
        let value = match vm.full_native_dereference_named(owner, &name) {
            Ok(value) => value,
            Err(error) => {
                context.error = Some(error);
                return 1;
            }
        };
        let tuple = DmValue::Tuple(vec![value.clone()]);
        let tuple_native = vm.full_native_transport_value(&tuple);
        let (tuple_payload, tuple_tag) = rustydream_jit::encode_native_value(tuple_native);
        unsafe {
            *slots.add(result) = tuple_payload;
            *tags.add(result) = tuple_tag;
        }
        let result_id = ValueId(result as u32);
        frame.values.insert(result_id, tuple.clone());
        frame.full_native_canonical_spills.insert(result_id, tuple);
        let projections = vm
            .native_tuple_projection_layouts
            .get(&(procedure, result_block, result as u32))
            .cloned()
            .unwrap_or_default();
        for (projected, index) in projections {
            if index != 0 {
                continue;
            }
            let native = vm.full_native_transport_value(&value);
            let (payload, tag) = rustydream_jit::encode_native_value(native);
            unsafe {
                *slots.add(projected.0 as usize) = payload;
                *tags.add(projected.0 as usize) = tag;
                *dirty_pointer.add(projected.0 as usize) = 2;
            }
            frame.values.insert(projected, value.clone());
            frame
                .full_native_canonical_spills
                .insert(projected, value.clone());
        }
        return if unsafe {
            vm.native_tier.complete_runtime_instruction_raw(
                procedure,
                state,
                state_pointer,
                dirty_pointer,
                fuel,
            )
        } {
            0
        } else {
            1
        };
    }
    if matches!(
        HELPER,
        rustydream_jit::NATIVE_HELPER_DIRECT_ENUMERATE
            | rustydream_jit::NATIVE_HELPER_DIRECT_ENUMERATE_ASSOC
    ) && instruction == u32::MAX
    {
        let Some((enumerator, destinations, fallthrough, exhausted_target)) =
            vm.native_tier.full_resolved_enumerator(procedure, state)
        else {
            context.error = Some(EcsVmError::Unsupported(format!(
                "resolved enumerator metadata is missing for procedure {procedure} state {state}"
            )));
            return 1;
        };
        let next = frame
            .enumerators
            .get_mut(&enumerator)
            .and_then(|(items, index)| {
                let value = items.get(*index).cloned();
                *index += usize::from(value.is_some());
                value
            });
        let target = if let Some(value) = next {
            let values = if HELPER == rustydream_jit::NATIVE_HELPER_DIRECT_ENUMERATE_ASSOC {
                match value {
                    DmValue::Tuple(mut pair) if pair.len() == 2 => {
                        let associated = pair.pop().unwrap();
                        let key = pair.pop().unwrap();
                        vec![associated, key]
                    }
                    value => vec![DmValue::Null, value],
                }
            } else {
                vec![match value {
                    DmValue::Tuple(pair) => pair.into_iter().next().unwrap_or(DmValue::Null),
                    value => value,
                }]
            };
            for ((kind, payload), value) in destinations.into_iter().zip(values) {
                let result = match (kind, payload) {
                    (9, Some(index)) => {
                        let Some(local) = frame.locals.get_mut(index as usize) else {
                            context.error = Some(EcsVmError::InvalidLocal(index as u8));
                            return 1;
                        };
                        *local = value.clone();
                        let Some(slot) = vm
                            .native_tier
                            .full_local_slot_index(procedure, index as usize)
                        else {
                            context.error = Some(EcsVmError::InvalidLocal(index as u8));
                            return 1;
                        };
                        let (payload, tag) = rustydream_jit::encode_native_value(
                            vm.full_native_transport_value(&value),
                        );
                        unsafe {
                            *slots.add(slot) = payload;
                            *tags.add(slot) = tag;
                        }
                        Ok(())
                    }
                    (10, Some(index)) => vm.store_global(index, value),
                    _ => Err(EcsVmError::Unsupported(
                        "resolved enumerator destination is not local/global".into(),
                    )),
                };
                if let Err(error) = result {
                    context.error = Some(error);
                    return 1;
                }
            }
            fallthrough
        } else {
            exhausted_target
        };
        if let Some(transfers) = vm.native_tier.full_edge_transfer(procedure, state, target) {
            for (parameter, argument) in transfers {
                if let Ok(value) = unsafe {
                    vm.full_native_runtime_value(frame, slots, tags, ValueId(argument as u32))
                } {
                    frame
                        .full_native_canonical_spills
                        .insert(ValueId(parameter as u32), value);
                }
            }
        }
        return if unsafe {
            vm.native_tier.complete_runtime_terminator_raw(
                procedure,
                state,
                target,
                slots,
                tags,
                state_pointer,
                dirty_pointer,
            )
        } {
            0
        } else {
            1
        };
    }
    if HELPER == rustydream_jit::NATIVE_HELPER_TERMINATOR && instruction == u32::MAX {
        if vm.profile_interval.is_some()
            && let Some(terminator) = frame
                .procedure
                .blocks
                .get(block_index as usize)
                .filter(|candidate| candidate.id.0 == block)
                .map(|block| &block.terminator)
        {
            let kind = match terminator {
                Terminator::Jump { .. } => "intrinsic-terminator:Jump".into(),
                Terminator::Branch { .. } => "intrinsic-terminator:Branch".into(),
                Terminator::OpenDreamBranch { opcode, .. } => {
                    format!("intrinsic-terminator:OpenDream:{opcode:02x}")
                }
                Terminator::Return { .. } => "intrinsic-terminator:Return".into(),
                Terminator::Throw { .. } => "intrinsic-terminator:Throw".into(),
                Terminator::Spawn { .. } => "intrinsic-terminator:Spawn".into(),
                Terminator::Unreachable => "intrinsic-terminator:Unreachable".into(),
            };
            *vm.native_host_requests.entry(kind).or_default() += 1;
        }
        let selected_target = match unsafe {
            vm.service_full_native_runtime_terminator(
                frame,
                block,
                block_index as usize,
                slots,
                tags,
            )
        } {
            Ok(Some(selected)) => frame
                .procedure
                .blocks
                .get(block_index as usize)
                .filter(|candidate| candidate.id.0 == block)
                .and_then(|block| match &block.terminator {
                    Terminator::OpenDreamBranch {
                        fallthrough,
                        target,
                        ..
                    } => Some(if selected { target.0 } else { fallthrough.0 }),
                    _ => None,
                }),
            Ok(None) => {
                return if frame
                    .procedure
                    .blocks
                    .get(block_index as usize)
                    .filter(|candidate| candidate.id.0 == block)
                    .is_some_and(|block| matches!(block.terminator, Terminator::Return { .. }))
                {
                    8
                } else {
                    1
                };
            }
            Err(error) => {
                context.error = Some(EcsVmError::Unsupported(format!(
                    "native runtime terminator failed in procedure {procedure} block {block}: {error}"
                )));
                return 1;
            }
        };
        let Some(target) = selected_target else {
            return 1;
        };
        let target_block_index = frame
            .procedure
            .blocks
            .iter()
            .position(|block| block.id.0 == target);
        let Some(target_block_index) = target_block_index else {
            return 1;
        };
        let edge_len = frame.procedure.blocks[target_block_index].parameters.len();
        for index in 0..edge_len {
            let (parameter, argument) = {
                let source = &frame.procedure.blocks[block_index as usize].terminator;
                let Terminator::OpenDreamBranch {
                    fallthrough,
                    fallthrough_arguments,
                    target: branch_target,
                    target_arguments,
                    ..
                } = source
                else {
                    return 1;
                };
                let arguments = if branch_target.0 == target {
                    target_arguments
                } else if fallthrough.0 == target {
                    fallthrough_arguments
                } else {
                    return 1;
                };
                let Some(argument) = arguments.get(index).copied() else {
                    return 1;
                };
                (
                    frame.procedure.blocks[target_block_index].parameters[index].value,
                    argument,
                )
            };
            match unsafe { vm.full_native_runtime_value(frame, slots, tags, argument) } {
                Ok(value) => {
                    frame.full_native_canonical_spills.insert(parameter, value);
                }
                Err(_) => {}
            }
        }
        return if unsafe {
            vm.native_tier.complete_runtime_terminator_raw(
                procedure,
                state,
                target,
                slots,
                tags,
                state_pointer,
                dirty_pointer,
            )
        } {
            0
        } else {
            1
        };
    }
    if HELPER == rustydream_jit::NATIVE_HELPER_TUPLE_ELEMENT
        && vm.profile_interval.is_some()
        && let Some(Operation::TupleElement { tuple, .. }) = frame
            .procedure
            .blocks
            .get(block_index as usize)
            .filter(|candidate| candidate.id.0 == block)
            .and_then(|block| block.instructions.get(instruction as usize))
            .map(|instruction| &instruction.operation)
    {
        let producer = frame.procedure.blocks[block_index as usize]
            .instructions
            .iter()
            .find(|candidate| candidate.result == Some(*tuple))
            .map(|producer| match &producer.operation {
                Operation::OpenDream { opcode, .. } => format!("opendream:{opcode:02x}"),
                operation => format!("{operation:?}"),
            })
            .unwrap_or_else(|| "cross-block-or-parameter".into());
        *vm.native_host_requests
            .entry(format!("tuple-miss:{producer}"))
            .or_default() += 1;
    }
    if HELPER == rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x87
        && vm.profile_interval.is_some()
        && let Some(Operation::OpenDream { operands, .. }) = frame
            .procedure
            .blocks
            .get(block_index as usize)
            .filter(|candidate| candidate.id.0 == block)
            .and_then(|block| block.instructions.get(instruction as usize))
            .map(|instruction| &instruction.operation)
    {
        let signature = operands
            .iter()
            .filter_map(|operand| match operand {
                OpenDreamOperand::Reference { kind, .. } => Some(kind.to_string()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(",");
        *vm.native_host_requests
            .entry(format!("opendream:0x87:refs[{signature}]"))
            .or_default() += 1;
    }
    match unsafe {
        vm.service_full_native_runtime_instruction::<HELPER>(
            frame,
            block,
            block_index as usize,
            instruction as usize,
            slots,
            tags,
            dirty_pointer,
            fuel,
            &mut context.yielded,
        )
    } {
        Ok(true)
            if unsafe {
                vm.native_tier.complete_runtime_instruction_raw(
                    procedure,
                    state,
                    state_pointer,
                    dirty_pointer,
                    fuel,
                )
            } =>
        {
            0
        }
        Ok(true) => 1,
        Ok(false) if context.yielded => 2,
        Ok(false) => 1,
        Err(error) => {
            context.error = Some(EcsVmError::Unsupported(format!(
                "native runtime intrinsic failed in procedure {procedure} block {} instruction {}: {error}",
                block, instruction
            )));
            1
        }
    }
}

macro_rules! native_runtime_entry {
    ($name:ident, $helper:expr) => {
        unsafe extern "C" fn $name(
            context: *mut std::ffi::c_void,
            block: u32,
            block_index: u32,
            instruction: u32,
            slots: *mut f64,
            tags: *mut u8,
            fuel: *mut usize,
            state_pointer: *mut u32,
            dirty_pointer: *mut u8,
        ) -> u8 {
            unsafe {
                service_full_native_runtime_intrinsic_typed::<{ $helper }>(
                    context,
                    block,
                    block_index,
                    instruction,
                    slots,
                    tags,
                    fuel,
                    state_pointer,
                    dirty_pointer,
                )
            }
        }
    };
}

native_runtime_entry!(native_terminator, rustydream_jit::NATIVE_HELPER_TERMINATOR);
native_runtime_entry!(
    native_direct_enumerate,
    rustydream_jit::NATIVE_HELPER_DIRECT_ENUMERATE
);
native_runtime_entry!(
    native_direct_enumerate_assoc,
    rustydream_jit::NATIVE_HELPER_DIRECT_ENUMERATE_ASSOC
);
native_runtime_entry!(
    native_direct_dereference_field,
    rustydream_jit::NATIVE_HELPER_DIRECT_DEREFERENCE_FIELD
);
native_runtime_entry!(
    native_direct_create_list,
    rustydream_jit::NATIVE_HELPER_DIRECT_CREATE_LIST
);
native_runtime_entry!(
    native_direct_create_object,
    rustydream_jit::NATIVE_HELPER_DIRECT_CREATE_OBJECT
);
native_runtime_entry!(
    native_direct_initial_field,
    rustydream_jit::NATIVE_HELPER_DIRECT_INITIAL_FIELD
);
native_runtime_entry!(
    native_direct_create_assoc_list,
    rustydream_jit::NATIVE_HELPER_DIRECT_CREATE_ASSOC_LIST
);
native_runtime_entry!(
    native_direct_store_reference,
    rustydream_jit::NATIVE_HELPER_DIRECT_STORE_REFERENCE
);
native_runtime_entry!(
    native_direct_append_reference,
    rustydream_jit::NATIVE_HELPER_DIRECT_APPEND_REFERENCE
);
native_runtime_entry!(
    native_direct_global_vars,
    rustydream_jit::NATIVE_HELPER_DIRECT_GLOBAL_VARS
);
native_runtime_entry!(
    native_direct_pick,
    rustydream_jit::NATIVE_HELPER_DIRECT_PICK
);
native_runtime_entry!(
    native_direct_dereference_index,
    rustydream_jit::NATIVE_HELPER_DIRECT_DEREFERENCE_INDEX
);
native_runtime_entry!(
    native_direct_load_local,
    rustydream_jit::NATIVE_HELPER_DIRECT_LOAD_LOCAL
);
native_runtime_entry!(
    native_direct_store_local,
    rustydream_jit::NATIVE_HELPER_DIRECT_STORE_LOCAL
);
native_runtime_entry!(
    native_ordinary_format_string,
    rustydream_jit::NATIVE_HELPER_ORDINARY_FORMAT_STRING
);
native_runtime_entry!(
    native_ordinary_capture_safepoint,
    rustydream_jit::NATIVE_HELPER_ORDINARY_CAPTURE_SAFEPOINT
);
native_runtime_entry!(native_load_local, rustydream_jit::NATIVE_HELPER_LOAD_LOCAL);
native_runtime_entry!(
    native_store_local,
    rustydream_jit::NATIVE_HELPER_STORE_LOCAL
);
native_runtime_entry!(
    native_load_global,
    rustydream_jit::NATIVE_HELPER_LOAD_GLOBAL
);
unsafe extern "C" fn native_direct_load_global(
    context: *mut std::ffi::c_void,
    global: u32,
    result_slot: u32,
    _unused: u32,
    slots: *mut f64,
    tags: *mut u8,
    _fuel: *mut usize,
    _state_pointer: *mut u32,
    _dirty_pointer: *mut u8,
) -> u8 {
    if context.is_null() || slots.is_null() || tags.is_null() {
        return 1;
    }
    let context = unsafe { &mut *context.cast::<FullNativeRuntimeContext>() };
    let vm = unsafe { &mut *context.vm };
    if vm.profile_interval.is_some() {
        vm.native_intrinsic_counts[rustydream_jit::NATIVE_HELPER_DIRECT_LOAD_GLOBAL] = vm
            .native_intrinsic_counts[rustydream_jit::NATIVE_HELPER_DIRECT_LOAD_GLOBAL]
            .saturating_add(1);
    }
    match vm.native_global_parts(global) {
        Ok((payload, tag)) => {
            unsafe {
                *slots.add(result_slot as usize) = payload;
                *tags.add(result_slot as usize) = tag;
            }
            0
        }
        Err(error) => {
            context.error = Some(error);
            1
        }
    }
}
unsafe extern "C" fn native_direct_store_global(
    context: *mut std::ffi::c_void,
    global: u32,
    value_slot: u32,
    _unused: u32,
    slots: *mut f64,
    tags: *mut u8,
    _fuel: *mut usize,
    _state_pointer: *mut u32,
    _dirty_pointer: *mut u8,
) -> u8 {
    if context.is_null() || slots.is_null() || tags.is_null() {
        return 1;
    }
    let context = unsafe { &mut *context.cast::<FullNativeRuntimeContext>() };
    let vm = unsafe { &mut *context.vm };
    if vm.profile_interval.is_some() {
        vm.native_intrinsic_counts[rustydream_jit::NATIVE_HELPER_DIRECT_STORE_GLOBAL] = vm
            .native_intrinsic_counts[rustydream_jit::NATIVE_HELPER_DIRECT_STORE_GLOBAL]
            .saturating_add(1);
    }
    let payload = unsafe { *slots.add(value_slot as usize) };
    let tag = unsafe { *tags.add(value_slot as usize) };
    let Some(native) = rustydream_jit::decode_native_value(payload, tag) else {
        context.error = Some(EcsVmError::Unsupported(format!(
            "direct native global store received invalid tag {tag}"
        )));
        return 1;
    };
    match vm
        .materialize_native_value(native)
        .and_then(|value| vm.store_global(global, value))
    {
        Ok(()) => 0,
        Err(error) => {
            context.error = Some(error);
            1
        }
    }
}
unsafe extern "C" fn native_direct_load_field(
    context: *mut std::ffi::c_void,
    object_slot: u32,
    result_slot: u32,
    name_id: u32,
    slots: *mut f64,
    tags: *mut u8,
    _fuel: *mut usize,
    _state_pointer: *mut u32,
    _dirty_pointer: *mut u8,
) -> u8 {
    if context.is_null() || slots.is_null() || tags.is_null() {
        return 1;
    }
    let context = unsafe { &mut *context.cast::<FullNativeRuntimeContext>() };
    let vm = unsafe { &mut *context.vm };
    if vm.profile_interval.is_some() {
        vm.native_intrinsic_counts[rustydream_jit::NATIVE_HELPER_DIRECT_LOAD_FIELD] = vm
            .native_intrinsic_counts[rustydream_jit::NATIVE_HELPER_DIRECT_LOAD_FIELD]
            .saturating_add(1);
    }
    let object =
        rustydream_jit::decode_native_value(unsafe { *slots.add(object_slot as usize) }, unsafe {
            *tags.add(object_slot as usize)
        })
        .and_then(|value| vm.materialize_native_value(value).ok());
    let Some(DmValue::Entity(entity)) = object else {
        context.error = Some(EcsVmError::ExpectedEntity);
        return 1;
    };
    let Some(name) = vm.module.strings.get(name_id as usize).cloned() else {
        context.error = Some(EcsVmError::UnknownField(format!("string#{name_id}")));
        return 1;
    };
    match vm.load_field(entity, &name) {
        Ok(value) => {
            let (payload, tag) =
                rustydream_jit::encode_native_value(vm.full_native_transport_value(&value));
            unsafe {
                *slots.add(result_slot as usize) = payload;
                *tags.add(result_slot as usize) = tag;
            }
            0
        }
        Err(error) => {
            context.error = Some(error);
            1
        }
    }
}
unsafe extern "C" fn native_direct_store_field(
    context: *mut std::ffi::c_void,
    object_slot: u32,
    value_slot: u32,
    name_id: u32,
    slots: *mut f64,
    tags: *mut u8,
    _fuel: *mut usize,
    _state_pointer: *mut u32,
    _dirty_pointer: *mut u8,
) -> u8 {
    if context.is_null() || slots.is_null() || tags.is_null() {
        return 1;
    }
    let context = unsafe { &mut *context.cast::<FullNativeRuntimeContext>() };
    let vm = unsafe { &mut *context.vm };
    if vm.profile_interval.is_some() {
        vm.native_intrinsic_counts[rustydream_jit::NATIVE_HELPER_DIRECT_STORE_FIELD] = vm
            .native_intrinsic_counts[rustydream_jit::NATIVE_HELPER_DIRECT_STORE_FIELD]
            .saturating_add(1);
    }
    let decode = |slot: u32| {
        rustydream_jit::decode_native_value(unsafe { *slots.add(slot as usize) }, unsafe {
            *tags.add(slot as usize)
        })
        .and_then(|value| vm.materialize_native_value(value).ok())
    };
    let Some(DmValue::Entity(entity)) = decode(object_slot) else {
        context.error = Some(EcsVmError::ExpectedEntity);
        return 1;
    };
    let Some(value) = decode(value_slot) else {
        context.error = Some(EcsVmError::Unsupported(
            "direct native field store received an invalid value tag".into(),
        ));
        return 1;
    };
    let Some(name) = vm.module.strings.get(name_id as usize).cloned() else {
        context.error = Some(EcsVmError::UnknownField(format!("string#{name_id}")));
        return 1;
    };
    match vm.store_field(entity, &name, value) {
        Ok(()) => 0,
        Err(error) => {
            context.error = Some(error);
            1
        }
    }
}
unsafe extern "C" fn native_direct_load_index(
    context: *mut std::ffi::c_void,
    collection_slot: u32,
    key_slot: u32,
    result_slot: u32,
    slots: *mut f64,
    tags: *mut u8,
    _fuel: *mut usize,
    _state_pointer: *mut u32,
    _dirty_pointer: *mut u8,
) -> u8 {
    if context.is_null() || slots.is_null() || tags.is_null() {
        return 1;
    }
    let context = unsafe { &mut *context.cast::<FullNativeRuntimeContext>() };
    let vm = unsafe { &mut *context.vm };
    if vm.profile_interval.is_some() {
        vm.native_intrinsic_counts[rustydream_jit::NATIVE_HELPER_DIRECT_LOAD_INDEX] = vm
            .native_intrinsic_counts[rustydream_jit::NATIVE_HELPER_DIRECT_LOAD_INDEX]
            .saturating_add(1);
    }
    let decode = |slot: u32| {
        rustydream_jit::decode_native_value(unsafe { *slots.add(slot as usize) }, unsafe {
            *tags.add(slot as usize)
        })
        .and_then(|value| vm.materialize_native_value(value).ok())
    };
    let (Some(collection), Some(key)) = (decode(collection_slot), decode(key_slot)) else {
        context.error = Some(EcsVmError::Unsupported(
            "direct native index load received an invalid value tag".into(),
        ));
        return 1;
    };
    match vm.list_get(&collection, &key) {
        Ok(value) => {
            let (payload, tag) =
                rustydream_jit::encode_native_value(vm.full_native_transport_value(&value));
            unsafe {
                *slots.add(result_slot as usize) = payload;
                *tags.add(result_slot as usize) = tag;
            }
            0
        }
        Err(error) => {
            context.error = Some(error);
            1
        }
    }
}
unsafe extern "C" fn native_direct_store_index(
    context: *mut std::ffi::c_void,
    collection_slot: u32,
    key_slot: u32,
    value_slot: u32,
    slots: *mut f64,
    tags: *mut u8,
    _fuel: *mut usize,
    _state_pointer: *mut u32,
    _dirty_pointer: *mut u8,
) -> u8 {
    if context.is_null() || slots.is_null() || tags.is_null() {
        return 1;
    }
    let context = unsafe { &mut *context.cast::<FullNativeRuntimeContext>() };
    let vm = unsafe { &mut *context.vm };
    if vm.profile_interval.is_some() {
        vm.native_intrinsic_counts[rustydream_jit::NATIVE_HELPER_DIRECT_STORE_INDEX] = vm
            .native_intrinsic_counts[rustydream_jit::NATIVE_HELPER_DIRECT_STORE_INDEX]
            .saturating_add(1);
    }
    let decode = |slot: u32| {
        rustydream_jit::decode_native_value(unsafe { *slots.add(slot as usize) }, unsafe {
            *tags.add(slot as usize)
        })
        .and_then(|value| vm.materialize_native_value(value).ok())
    };
    let (Some(collection), Some(key), Some(value)) = (
        decode(collection_slot),
        decode(key_slot),
        decode(value_slot),
    ) else {
        context.error = Some(EcsVmError::Unsupported(
            "direct native index store received an invalid value tag".into(),
        ));
        return 1;
    };
    match vm.list_set(&collection, key, value) {
        Ok(()) => 0,
        Err(error) => {
            context.error = Some(error);
            1
        }
    }
}
unsafe extern "C" fn native_direct_list_contains(
    context: *mut std::ffi::c_void,
    needle_slot: u32,
    collection_slot: u32,
    result_slot: u32,
    slots: *mut f64,
    tags: *mut u8,
    _fuel: *mut usize,
    _state_pointer: *mut u32,
    _dirty_pointer: *mut u8,
) -> u8 {
    if context.is_null() || slots.is_null() || tags.is_null() {
        return 1;
    }
    let context = unsafe { &mut *context.cast::<FullNativeRuntimeContext>() };
    let vm = unsafe { &mut *context.vm };
    if vm.profile_interval.is_some() {
        vm.native_intrinsic_counts[rustydream_jit::NATIVE_HELPER_DIRECT_LIST_CONTAINS] = vm
            .native_intrinsic_counts[rustydream_jit::NATIVE_HELPER_DIRECT_LIST_CONTAINS]
            .saturating_add(1);
    }
    let decode = |slot: u32| {
        rustydream_jit::decode_native_value(unsafe { *slots.add(slot as usize) }, unsafe {
            *tags.add(slot as usize)
        })
        .and_then(|value| vm.materialize_native_value(value).ok())
    };
    let (Some(needle), Some(collection)) = (decode(needle_slot), decode(collection_slot)) else {
        context.error = Some(EcsVmError::Unsupported(
            "direct native list membership received an invalid value tag".into(),
        ));
        return 1;
    };
    let contains = match vm.value_is_in(&needle, &collection) {
        Ok(contains) => contains,
        Err(error) => {
            context.error = Some(error);
            return 1;
        }
    };
    let (payload, tag) = rustydream_jit::encode_native_value(rustydream_jit::NativeValue::Number(
        contains as u8 as f64,
    ));
    unsafe {
        *slots.add(result_slot as usize) = payload;
        *tags.add(result_slot as usize) = tag;
    }
    0
}
unsafe extern "C" fn native_direct_length(
    context: *mut std::ffi::c_void,
    value_slot: u32,
    result_slot: u32,
    _unused: u32,
    slots: *mut f64,
    tags: *mut u8,
    _fuel: *mut usize,
    _state_pointer: *mut u32,
    _dirty_pointer: *mut u8,
) -> u8 {
    if context.is_null() || slots.is_null() || tags.is_null() {
        return 1;
    }
    let context = unsafe { &mut *context.cast::<FullNativeRuntimeContext>() };
    let vm = unsafe { &mut *context.vm };
    if vm.profile_interval.is_some() {
        vm.native_intrinsic_counts[rustydream_jit::NATIVE_HELPER_DIRECT_LENGTH] = vm
            .native_intrinsic_counts[rustydream_jit::NATIVE_HELPER_DIRECT_LENGTH]
            .saturating_add(1);
    }
    let value =
        rustydream_jit::decode_native_value(unsafe { *slots.add(value_slot as usize) }, unsafe {
            *tags.add(value_slot as usize)
        })
        .and_then(|value| vm.materialize_native_value(value).ok());
    let Some(value) = value else {
        context.error = Some(EcsVmError::Unsupported(
            "direct native length received an invalid value tag".into(),
        ));
        return 1;
    };
    match unary(vm.runtime.as_ref(), UnaryOperation::Length, value) {
        Ok(value) => {
            let (payload, tag) =
                rustydream_jit::encode_native_value(vm.full_native_transport_value(&value));
            unsafe {
                *slots.add(result_slot as usize) = payload;
                *tags.add(result_slot as usize) = tag;
            }
            0
        }
        Err(error) => {
            context.error = Some(error);
            1
        }
    }
}
unsafe extern "C" fn native_ordinary_create_list(
    context: *mut std::ffi::c_void,
    input_start: u32,
    input_count: u32,
    result_slot: u32,
    slots: *mut f64,
    tags: *mut u8,
    _fuel: *mut usize,
    _state_pointer: *mut u32,
    _dirty_pointer: *mut u8,
) -> u8 {
    if context.is_null() || slots.is_null() || tags.is_null() {
        return 1;
    }
    let context = unsafe { &mut *context.cast::<FullNativeRuntimeContext>() };
    let vm = unsafe { &mut *context.vm };
    if vm.profile_interval.is_some() {
        vm.native_intrinsic_counts[rustydream_jit::NATIVE_HELPER_ORDINARY_CREATE_LIST] = vm
            .native_intrinsic_counts[rustydream_jit::NATIVE_HELPER_ORDINARY_CREATE_LIST]
            .saturating_add(1);
    }
    let mut values = Vec::with_capacity(input_count as usize);
    for offset in 0..input_count {
        let slot = input_start.saturating_add(offset) as usize;
        let Some(value) =
            rustydream_jit::decode_native_value(unsafe { *slots.add(slot) }, unsafe {
                *tags.add(slot)
            })
            .and_then(|value| vm.materialize_native_value(value).ok())
        else {
            context.error = Some(EcsVmError::Unsupported(
                "ordinary native list creation received an invalid value tag".into(),
            ));
            return 1;
        };
        values.push(value);
    }
    let value = DmValue::list(values);
    let (payload, tag) =
        rustydream_jit::encode_native_value(vm.full_native_transport_value(&value));
    unsafe {
        *slots.add(result_slot as usize) = payload;
        *tags.add(result_slot as usize) = tag;
    }
    0
}

unsafe extern "C" fn native_ordinary_binary(
    context: *mut std::ffi::c_void,
    lhs_slot: u32,
    rhs_slot: u32,
    descriptor: u32,
    slots: *mut f64,
    tags: *mut u8,
    _fuel: *mut usize,
    _state_pointer: *mut u32,
    _dirty_pointer: *mut u8,
) -> u8 {
    if context.is_null() || slots.is_null() || tags.is_null() {
        return 1;
    }
    let context = unsafe { &mut *context.cast::<FullNativeRuntimeContext>() };
    let vm = unsafe { &mut *context.vm };
    if vm.profile_interval.is_some() {
        vm.native_intrinsic_counts[rustydream_jit::NATIVE_HELPER_ORDINARY_BINARY] = vm
            .native_intrinsic_counts[rustydream_jit::NATIVE_HELPER_ORDINARY_BINARY]
            .saturating_add(1);
    }
    let decode = |slot: u32| {
        rustydream_jit::decode_native_value(unsafe { *slots.add(slot as usize) }, unsafe {
            *tags.add(slot as usize)
        })
        .and_then(|value| vm.materialize_native_value(value).ok())
    };
    let (Some(lhs), Some(rhs)) = (decode(lhs_slot), decode(rhs_slot)) else {
        context.error = Some(EcsVmError::Unsupported(
            "ordinary native binary received an invalid value tag".into(),
        ));
        return 1;
    };
    let operation = match descriptor >> 24 {
        0 => BinaryOperation::Add,
        1 => BinaryOperation::Subtract,
        2 => BinaryOperation::Multiply,
        3 => BinaryOperation::Divide,
        4 => BinaryOperation::Modulus,
        5 => BinaryOperation::Equal,
        6 => BinaryOperation::NotEqual,
        7 => BinaryOperation::Less,
        8 => BinaryOperation::LessEqual,
        9 => BinaryOperation::Greater,
        10 => BinaryOperation::GreaterEqual,
        _ => return 1,
    };
    match binary(operation, lhs, rhs) {
        Ok(value) => {
            let (payload, tag) =
                rustydream_jit::encode_native_value(vm.full_native_transport_value(&value));
            let result = (descriptor & 0x00ff_ffff) as usize;
            unsafe {
                *slots.add(result) = payload;
                *tags.add(result) = tag;
            }
            0
        }
        Err(error) => {
            context.error = Some(error);
            1
        }
    }
}

unsafe extern "C" fn native_ordinary_unary(
    context: *mut std::ffi::c_void,
    value_slot: u32,
    result_slot: u32,
    operation: u32,
    slots: *mut f64,
    tags: *mut u8,
    _fuel: *mut usize,
    _state_pointer: *mut u32,
    _dirty_pointer: *mut u8,
) -> u8 {
    if context.is_null() || slots.is_null() || tags.is_null() {
        return 1;
    }
    let context = unsafe { &mut *context.cast::<FullNativeRuntimeContext>() };
    let vm = unsafe { &mut *context.vm };
    if vm.profile_interval.is_some() {
        vm.native_intrinsic_counts[rustydream_jit::NATIVE_HELPER_ORDINARY_UNARY] = vm
            .native_intrinsic_counts[rustydream_jit::NATIVE_HELPER_ORDINARY_UNARY]
            .saturating_add(1);
    }
    let Some(value) =
        rustydream_jit::decode_native_value(unsafe { *slots.add(value_slot as usize) }, unsafe {
            *tags.add(value_slot as usize)
        })
        .and_then(|value| vm.materialize_native_value(value).ok())
    else {
        context.error = Some(EcsVmError::Unsupported(
            "ordinary native unary received an invalid value tag".into(),
        ));
        return 1;
    };
    let operation = match operation {
        0 => UnaryOperation::BooleanNot,
        1 => UnaryOperation::Negate,
        2 => UnaryOperation::BitNot,
        3 => UnaryOperation::IsNull,
        4 => UnaryOperation::Length,
        5 => UnaryOperation::Abs,
        6 => UnaryOperation::Sqrt,
        7 => UnaryOperation::Sin,
        8 => UnaryOperation::Cos,
        9 => UnaryOperation::Tan,
        10 => UnaryOperation::ArcSin,
        11 => UnaryOperation::ArcCos,
        12 => UnaryOperation::ArcTan,
        13 => UnaryOperation::NaturalLog,
        _ => return 1,
    };
    match unary(vm.runtime.as_ref(), operation, value) {
        Ok(value) => {
            let (payload, tag) =
                rustydream_jit::encode_native_value(vm.full_native_transport_value(&value));
            unsafe {
                *slots.add(result_slot as usize) = payload;
                *tags.add(result_slot as usize) = tag;
            }
            0
        }
        Err(error) => {
            context.error = Some(error);
            1
        }
    }
}
native_runtime_entry!(native_load_index, rustydream_jit::NATIVE_HELPER_LOAD_INDEX);
native_runtime_entry!(native_load_field, rustydream_jit::NATIVE_HELPER_LOAD_FIELD);
native_runtime_entry!(
    native_store_global,
    rustydream_jit::NATIVE_HELPER_STORE_GLOBAL
);
native_runtime_entry!(
    native_store_index,
    rustydream_jit::NATIVE_HELPER_STORE_INDEX
);
native_runtime_entry!(
    native_store_field,
    rustydream_jit::NATIVE_HELPER_STORE_FIELD
);
native_runtime_entry!(native_binary, rustydream_jit::NATIVE_HELPER_BINARY);
native_runtime_entry!(native_unary, rustydream_jit::NATIVE_HELPER_UNARY);
native_runtime_entry!(
    native_create_list,
    rustydream_jit::NATIVE_HELPER_CREATE_LIST
);
native_runtime_entry!(
    native_tuple_element,
    rustydream_jit::NATIVE_HELPER_TUPLE_ELEMENT
);
native_runtime_entry!(
    native_format_string,
    rustydream_jit::NATIVE_HELPER_FORMAT_STRING
);
native_runtime_entry!(native_discard, rustydream_jit::NATIVE_HELPER_DISCARD);
native_runtime_entry!(native_constant, rustydream_jit::NATIVE_HELPER_CONSTANT);
native_runtime_entry!(native_call, rustydream_jit::NATIVE_HELPER_CALL);
native_runtime_entry!(
    native_peek_reference,
    rustydream_jit::NATIVE_HELPER_PEEK_REFERENCE
);
native_runtime_entry!(
    native_opendream,
    rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE
);
native_runtime_entry!(
    native_op_01,
    rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x01
);
native_runtime_entry!(
    native_op_06,
    rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x06
);
native_runtime_entry!(
    native_op_09,
    rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x09
);
native_runtime_entry!(
    native_op_24,
    rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x24
);
native_runtime_entry!(
    native_op_2a,
    rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x2a
);
native_runtime_entry!(
    native_op_2b,
    rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x2b
);
native_runtime_entry!(
    native_op_2c,
    rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x2c
);
native_runtime_entry!(
    native_op_3c,
    rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x3c
);
native_runtime_entry!(
    native_op_40,
    rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x40
);
native_runtime_entry!(
    native_op_42,
    rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x42
);
native_runtime_entry!(
    native_op_47,
    rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x47
);
native_runtime_entry!(
    native_op_48,
    rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x48
);
native_runtime_entry!(
    native_op_49,
    rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x49
);
native_runtime_entry!(
    native_op_54,
    rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x54
);
native_runtime_entry!(
    native_op_69,
    rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x69
);
native_runtime_entry!(
    native_op_81,
    rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x81
);
native_runtime_entry!(
    native_op_85,
    rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x85
);
native_runtime_entry!(
    native_op_86,
    rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x86
);
native_runtime_entry!(
    native_op_87,
    rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x87
);
native_runtime_entry!(
    native_op_95,
    rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x95
);
native_runtime_entry!(
    native_op_96,
    rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x96
);
native_runtime_entry!(
    native_op_97,
    rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x97
);
native_runtime_entry!(
    native_op_9a,
    rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x9a
);
native_runtime_entry!(
    native_op_9b,
    rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x9b
);

const fn full_native_runtime_helpers()
-> [rustydream_jit::NativeRuntimeHelper; rustydream_jit::NATIVE_RUNTIME_HELPER_COUNT] {
    let mut helpers = [native_opendream as rustydream_jit::NativeRuntimeHelper;
        rustydream_jit::NATIVE_RUNTIME_HELPER_COUNT];
    helpers[rustydream_jit::NATIVE_HELPER_TERMINATOR] = native_terminator;
    helpers[rustydream_jit::NATIVE_HELPER_DIRECT_ENUMERATE] = native_direct_enumerate;
    helpers[rustydream_jit::NATIVE_HELPER_DIRECT_ENUMERATE_ASSOC] = native_direct_enumerate_assoc;
    helpers[rustydream_jit::NATIVE_HELPER_DIRECT_DEREFERENCE_FIELD] =
        native_direct_dereference_field;
    helpers[rustydream_jit::NATIVE_HELPER_DIRECT_CREATE_LIST] = native_direct_create_list;
    helpers[rustydream_jit::NATIVE_HELPER_LOAD_LOCAL] = native_load_local;
    helpers[rustydream_jit::NATIVE_HELPER_STORE_LOCAL] = native_store_local;
    helpers[rustydream_jit::NATIVE_HELPER_LOAD_GLOBAL] = native_load_global;
    helpers[rustydream_jit::NATIVE_HELPER_LOAD_INDEX] = native_load_index;
    helpers[rustydream_jit::NATIVE_HELPER_LOAD_FIELD] = native_load_field;
    helpers[rustydream_jit::NATIVE_HELPER_STORE_GLOBAL] = native_store_global;
    helpers[rustydream_jit::NATIVE_HELPER_STORE_INDEX] = native_store_index;
    helpers[rustydream_jit::NATIVE_HELPER_STORE_FIELD] = native_store_field;
    helpers[rustydream_jit::NATIVE_HELPER_BINARY] = native_binary;
    helpers[rustydream_jit::NATIVE_HELPER_UNARY] = native_unary;
    helpers[rustydream_jit::NATIVE_HELPER_CREATE_LIST] = native_create_list;
    helpers[rustydream_jit::NATIVE_HELPER_TUPLE_ELEMENT] = native_tuple_element;
    helpers[rustydream_jit::NATIVE_HELPER_FORMAT_STRING] = native_format_string;
    helpers[rustydream_jit::NATIVE_HELPER_DISCARD] = native_discard;
    helpers[rustydream_jit::NATIVE_HELPER_CONSTANT] = native_constant;
    helpers[rustydream_jit::NATIVE_HELPER_CALL] = native_call;
    helpers[rustydream_jit::NATIVE_HELPER_PEEK_REFERENCE] = native_peek_reference;
    helpers[rustydream_jit::NATIVE_HELPER_DIRECT_LOAD_GLOBAL] = native_direct_load_global;
    helpers[rustydream_jit::NATIVE_HELPER_DIRECT_STORE_GLOBAL] = native_direct_store_global;
    helpers[rustydream_jit::NATIVE_HELPER_DIRECT_LOAD_FIELD] = native_direct_load_field;
    helpers[rustydream_jit::NATIVE_HELPER_DIRECT_STORE_FIELD] = native_direct_store_field;
    helpers[rustydream_jit::NATIVE_HELPER_DIRECT_LOAD_INDEX] = native_direct_load_index;
    helpers[rustydream_jit::NATIVE_HELPER_DIRECT_STORE_INDEX] = native_direct_store_index;
    helpers[rustydream_jit::NATIVE_HELPER_DIRECT_LIST_CONTAINS] = native_direct_list_contains;
    helpers[rustydream_jit::NATIVE_HELPER_DIRECT_LENGTH] = native_direct_length;
    helpers[rustydream_jit::NATIVE_HELPER_ORDINARY_CREATE_LIST] = native_ordinary_create_list;
    helpers[rustydream_jit::NATIVE_HELPER_ORDINARY_BINARY] = native_ordinary_binary;
    helpers[rustydream_jit::NATIVE_HELPER_ORDINARY_UNARY] = native_ordinary_unary;
    helpers[rustydream_jit::NATIVE_HELPER_DIRECT_CREATE_OBJECT] = native_direct_create_object;
    helpers[rustydream_jit::NATIVE_HELPER_DIRECT_INITIAL_FIELD] = native_direct_initial_field;
    helpers[rustydream_jit::NATIVE_HELPER_DIRECT_CREATE_ASSOC_LIST] =
        native_direct_create_assoc_list;
    helpers[rustydream_jit::NATIVE_HELPER_DIRECT_STORE_REFERENCE] = native_direct_store_reference;
    helpers[rustydream_jit::NATIVE_HELPER_DIRECT_APPEND_REFERENCE] = native_direct_append_reference;
    helpers[rustydream_jit::NATIVE_HELPER_DIRECT_GLOBAL_VARS] = native_direct_global_vars;
    helpers[rustydream_jit::NATIVE_HELPER_DIRECT_PICK] = native_direct_pick;
    helpers[rustydream_jit::NATIVE_HELPER_DIRECT_DEREFERENCE_INDEX] =
        native_direct_dereference_index;
    helpers[rustydream_jit::NATIVE_HELPER_DIRECT_LOAD_LOCAL] = native_direct_load_local;
    helpers[rustydream_jit::NATIVE_HELPER_DIRECT_STORE_LOCAL] = native_direct_store_local;
    helpers[rustydream_jit::NATIVE_HELPER_ORDINARY_FORMAT_STRING] = native_ordinary_format_string;
    helpers[rustydream_jit::NATIVE_HELPER_ORDINARY_CAPTURE_SAFEPOINT] =
        native_ordinary_capture_safepoint;
    helpers[rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x01] = native_op_01;
    helpers[rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x06] = native_op_06;
    helpers[rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x09] = native_op_09;
    helpers[rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x24] = native_op_24;
    helpers[rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x2a] = native_op_2a;
    helpers[rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x2b] = native_op_2b;
    helpers[rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x2c] = native_op_2c;
    helpers[rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x3c] = native_op_3c;
    helpers[rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x40] = native_op_40;
    helpers[rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x42] = native_op_42;
    helpers[rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x47] = native_op_47;
    helpers[rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x48] = native_op_48;
    helpers[rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x49] = native_op_49;
    helpers[rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x54] = native_op_54;
    helpers[rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x69] = native_op_69;
    helpers[rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x81] = native_op_81;
    helpers[rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x85] = native_op_85;
    helpers[rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x86] = native_op_86;
    helpers[rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x87] = native_op_87;
    helpers[rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x95] = native_op_95;
    helpers[rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x96] = native_op_96;
    helpers[rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x97] = native_op_97;
    helpers[rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x9a] = native_op_9a;
    helpers[rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x9b] = native_op_9b;
    helpers
}

// Each generated semantic state calls a compile-selected table entry. The
// individual entries are intentionally distinct symbols so their bodies can
// be narrowed independently without changing the Cranelift ABI.
static FULL_NATIVE_RUNTIME_HELPERS: [rustydream_jit::NativeRuntimeHelper;
    rustydream_jit::NATIVE_RUNTIME_HELPER_COUNT] = full_native_runtime_helpers();

impl EcsVm {
    unsafe fn publish_full_native_single_output(
        &mut self,
        frame: &mut ExecutionFrame,
        procedure: u32,
        block: u32,
        producer: usize,
        value: DmValue,
        slots: *mut f64,
        tags: *mut u8,
        dirty: *mut u8,
    ) {
        let tuple = DmValue::Tuple(vec![value.clone()]);
        let (payload, tag) =
            rustydream_jit::encode_native_value(self.full_native_transport_value(&tuple));
        unsafe {
            *slots.add(producer) = payload;
            *tags.add(producer) = tag;
        }
        let producer_id = ValueId(producer as u32);
        frame.values.insert(producer_id, tuple.clone());
        frame
            .full_native_canonical_spills
            .insert(producer_id, tuple);
        let projections = self
            .native_tuple_projection_layouts
            .get(&(procedure, block, producer as u32))
            .cloned()
            .unwrap_or_default();
        for (projected, index) in projections {
            if index != 0 {
                continue;
            }
            let (payload, tag) =
                rustydream_jit::encode_native_value(self.full_native_transport_value(&value));
            unsafe {
                *slots.add(projected.0 as usize) = payload;
                *tags.add(projected.0 as usize) = tag;
                *dirty.add(projected.0 as usize) = 2;
            }
            frame.values.insert(projected, value.clone());
            frame
                .full_native_canonical_spills
                .insert(projected, value.clone());
        }
    }

    fn stringify(&self, value: &DmValue) -> String {
        match value {
            DmValue::Type(id) => self
                .runtime
                .type_path(*id)
                .unwrap_or_else(|| format!("type#{id}")),
            DmValue::List(list) | DmValue::AssociativeList(list) => list
                .values()
                .iter()
                .map(|value| self.stringify(value))
                .collect::<Vec<_>>()
                .join(","),
            DmValue::Tuple(values) => values
                .iter()
                .map(|value| self.stringify(value))
                .collect::<Vec<_>>()
                .join(","),
            value => dm_string(value),
        }
    }

    fn reference_string(&self, value: &DmValue) -> String {
        match value {
            DmValue::Entity(entity) => format!("0x{:x}", entity.to_bits()),
            value => self.stringify(value),
        }
    }

    fn perform_output(&mut self, target: DmValue, value: DmValue) -> Result<(), EcsVmError> {
        match target {
            DmValue::Null | DmValue::Number(_) => Ok(()),
            DmValue::OutputTarget(target) => self.runtime.output(&mut self.world, target, value),
            DmValue::Entity(entity) if self.world.get::<DmSavefile>(entity).is_some() => {
                self.savefile_output_current(entity, &value)
            }
            DmValue::Entity(entity) => {
                self.runtime
                    .output(&mut self.world, DmOutputTarget::Entity(entity), value)
            }
            other => Err(EcsVmError::Unsupported(format!(
                "output target {other:?} requires OperatorOutput/resource support"
            ))),
        }
    }

    fn materialize_call_arguments(
        &self,
        target: u32,
        raw: &CallArguments,
        values: &ValueSlots,
        current: &[DmValue],
    ) -> Result<Vec<DmValue>, EcsVmError> {
        let get = |id: &ValueId| values.get(id).cloned().ok_or(EcsVmError::MissingValue(*id));
        let entries: Vec<(DmValue, DmValue)> = match raw {
            CallArguments::None => Vec::new(),
            CallArguments::ForwardCurrent => current
                .iter()
                .cloned()
                .map(|value| (DmValue::Null, value))
                .collect(),
            CallArguments::Positional(ids) => ids
                .iter()
                .map(|id| Ok((DmValue::Null, get(id)?)))
                .collect::<Result<_, EcsVmError>>()?,
            CallArguments::Keyed(ids) => ids
                .iter()
                .map(|(key, value)| Ok((get(key)?, get(value)?)))
                .collect::<Result<_, EcsVmError>>()?,
            CallArguments::ArgList(id) => match get(id)? {
                DmValue::Null => Vec::new(),
                DmValue::List(list) | DmValue::AssociativeList(list) => {
                    // DM has one mutable list kind. A value created as
                    // `list()` may acquire named arglist entries later without
                    // changing its Rust enum tag, so inspect associations
                    // rather than treating the tag as semantic.
                    let associations = list.association_entries();
                    list.values()
                        .into_iter()
                        .map(|entry| {
                            associations
                                .iter()
                                .find(|(key, _)| key == &entry)
                                .map(|(_, value)| (entry.clone(), value.clone()))
                                .unwrap_or((DmValue::Null, entry))
                        })
                        .collect()
                }
                _ => return Err(EcsVmError::ExpectedList),
            },
        };
        let procedure = self.procedure(target)?;
        let accepts_unknown_named_arguments = native::accepts_unknown_named_arguments(procedure);
        // Preserve the number of arguments the caller actually supplied.
        // Procedure frames pad their formal slots separately; eagerly padding
        // here changes native semantics because DM distinguishes round(x)
        // from round(x, null), and it also makes `args.len` report formals
        // which were never passed.
        let mut result = Vec::new();
        let mut positional = 0usize;
        for (key, value) in entries {
            if matches!(key, DmValue::Null) {
                if positional < result.len() {
                    result[positional] = value;
                } else {
                    result.push(value);
                }
                positional += 1;
                continue;
            }
            let DmValue::String(name) = key else {
                return Err(EcsVmError::Unsupported(
                    "argument key must be a string or null".into(),
                ));
            };
            let Some(index) = procedure
                .parameters
                .iter()
                .position(|parameter| parameter.name == name)
            else {
                if accepts_unknown_named_arguments {
                    result.push(value);
                    continue;
                }
                return Err(EcsVmError::Unsupported(format!(
                    "unknown named argument `{name}` for procedure {target}"
                )));
            };
            if result.len() <= index {
                result.resize(index + 1, DmValue::Null);
            }
            result[index] = value;
        }
        Ok(result)
    }

    fn materialize_value_arguments(
        &self,
        target: u32,
        argument_type: u8,
        raw: &[DmValue],
    ) -> Result<Vec<DmValue>, EcsVmError> {
        if argument_type != 2 {
            return Ok(raw.to_vec());
        }
        if raw.len() % 2 != 0 {
            return Err(EcsVmError::Unsupported(format!(
                "keyed constructor call has {} stack values",
                raw.len()
            )));
        }
        let procedure = self.procedure(target)?;
        let mut result = Vec::new();
        let mut positional = 0usize;
        for pair in raw.chunks_exact(2) {
            if matches!(pair[0], DmValue::Null) {
                if positional < result.len() {
                    result[positional] = pair[1].clone();
                } else {
                    result.push(pair[1].clone());
                }
                positional += 1;
                continue;
            }
            let DmValue::String(name) = &pair[0] else {
                return Err(EcsVmError::Unsupported(
                    "constructor argument key must be text".into(),
                ));
            };
            let index = procedure
                .parameters
                .iter()
                .position(|parameter| parameter.name == *name)
                .ok_or_else(|| {
                    EcsVmError::Unsupported(format!(
                        "unknown named constructor argument `{name}` for procedure {target}"
                    ))
                })?;
            if result.len() <= index {
                result.resize(index + 1, DmValue::Null);
            }
            result[index] = pair[1].clone();
        }
        Ok(result)
    }

    pub fn new(module: mir::Module) -> Result<Self, EcsVmError> {
        Self::new_inner(module, false, false, None, None)
    }

    /// Construct from MIR that has already passed the RustyDream optimizer.
    /// Cache-backed servers use this to avoid another whole-program pass over
    /// tens of thousands of procedures on every launch.
    pub fn new_optimized(module: mir::Module) -> Result<Self, EcsVmError> {
        Self::new_inner(module, true, false, None, None)
    }

    pub fn new_optimized_full_native(module: mir::Module) -> Result<Self, EcsVmError> {
        Self::new_inner(module, true, true, None, None)
    }

    pub fn new_optimized_full_native_with_analysis(
        module: mir::Module,
        analysis: rustydream_ir::analysis::ModuleAnalysis,
    ) -> Result<Self, EcsVmError> {
        Self::new_inner(module, true, true, Some(analysis), None)
    }

    pub fn new_optimized_full_native_with_analysis_and_lowering(
        module: mir::Module,
        analysis: rustydream_ir::analysis::ModuleAnalysis,
        lowering: rustydream_jit::NativeLoweringCache,
    ) -> Result<Self, EcsVmError> {
        Self::new_inner(module, true, true, Some(analysis), Some(lowering))
    }

    fn new_inner(
        mut module: mir::Module,
        already_optimized: bool,
        production_full_native: bool,
        cached_analysis: Option<rustydream_ir::analysis::ModuleAnalysis>,
        cached_lowering: Option<rustydream_jit::NativeLoweringCache>,
    ) -> Result<Self, EcsVmError> {
        mir::verify_module(&module)
            .map_err(|error| EcsVmError::Unsupported(format!("invalid module: {error}")))?;
        if !already_optimized {
            rustydream_ir::optimize::optimize_module_in_place(&mut module);
        }
        mir::verify_module(&module).map_err(|error| {
            EcsVmError::Unsupported(format!("optimizer produced invalid MIR: {error}"))
        })?;
        // Production construction is unconditionally full-native.  The old
        // environment rollout switch could silently put a server back on the
        // interpreter/region compatibility stack and made acceptance results
        // depend on ambient process state.
        let native_full_enabled = production_full_native;
        let native_tier = if native_full_enabled {
            if let (Some(analysis), Some(lowering)) =
                (cached_analysis.as_ref(), cached_lowering.as_ref())
            {
                rustydream_jit::CompiledModule::compile_optimized_full_only_with_analysis_and_lowering(
                    &module, analysis, lowering,
                )
            } else if let Some(analysis) = cached_analysis.as_ref() {
                rustydream_jit::CompiledModule::compile_optimized_full_only_with_analysis(
                    &module, analysis,
                )
            } else {
                rustydream_jit::CompiledModule::compile_optimized_full_only(&module)
            }
        } else {
            rustydream_jit::CompiledModule::compile_optimized(&module)
        }
        .map_err(|error| {
            EcsVmError::Unsupported(format!("cannot initialize Cranelift tier: {error}"))
        })?;
        let mut world = World::new();
        let global_slots = Arc::new(FastRwLock::new(vec![
            DmValue::Null;
            module.global_count as usize
        ]));
        let reference_counts = DmReferenceCounts::default();
        let global_revision = Arc::new(AtomicU64::new(0));
        world.insert_resource(DmGlobals(GlobalSlots(global_slots.clone())));
        world.insert_resource(reference_counts.clone());
        world.insert_resource(DmClock::default());
        world.insert_resource(DmWorldTime::default());
        world.insert_resource(map_loader::TurfIndex::default());
        world.insert_resource(AppearanceDirtyAny(Arc::new(AtomicBool::new(false))));
        world.insert_resource(AppearanceDirtyQueue(Arc::new(Mutex::new(Vec::new()))));
        let native_string_ids = module
            .strings
            .iter()
            .enumerate()
            .filter_map(|(id, value)| u32::try_from(id).ok().map(|id| (value.clone(), id)))
            .collect();
        let prepared_procedures: Vec<_> = std::mem::take(&mut module.procedures)
            .into_iter()
            .map(Arc::new)
            .collect();
        let mut procedure_live_args = vec![
            false;
            prepared_procedures
                .iter()
                .map(|procedure| procedure.id as usize)
                .max()
                .map_or(0, |maximum| maximum + 1)
        ];
        for procedure in &prepared_procedures {
            procedure_live_args[procedure.id as usize] = procedure_needs_live_args(procedure);
        }
        let mut native_tuple_projection_layouts = HashMap::new();
        for procedure in &prepared_procedures {
            for block in &procedure.blocks {
                for instruction in &block.instructions {
                    let Operation::TupleElement { tuple, index } = instruction.operation else {
                        continue;
                    };
                    let Some(projected) = instruction.result else {
                        continue;
                    };
                    native_tuple_projection_layouts
                        .entry((procedure.id, block.id.0, tuple.0))
                        .or_insert_with(Vec::new)
                        .push((projected, index));
                }
            }
        }
        let procedure_count = prepared_procedures.len();
        let global_count = module.global_count as usize;
        Ok(Self {
            world,
            ready_fibers: VecDeque::new(),
            background_failures: VecDeque::new(),
            runtime_errors: VecDeque::new(),
            module,
            native_string_ids,
            prepared_procedures,
            procedure_live_args,
            native_tier,
            native_atomic_enabled: true,
            native_direct_enabled: true,
            // Entry/reentry regions are an interpreter-oracle compatibility
            // tier only. A production full-native VM must never layer them
            // beneath ordinary/full generated execution.
            native_regions_enabled: !native_full_enabled,
            native_full_enabled,
            // Retained only for explicit interpreter-oracle VMs.
            native_region_min_instructions: 2,
            instruction_budget: 100_000,
            scheduler_quantum: 100_000,
            scheduler_wall_slice: Duration::from_millis(10),
            scheduler_tick_duration: Duration::from_millis(100),
            scheduler_tick_accounting: false,
            scheduler_cpu_elapsed: Duration::ZERO,
            scheduler_host_maintenance_elapsed: Duration::ZERO,
            scheduler_active_started: None,
            execution_timeout: None,
            active_deadline: None,
            active_scheduler_deadline: None,
            progress_interval: None,
            executed_instructions: 0,
            lifetime_mir_instructions: 0,
            lifetime_native_safepoints: 0,
            profile_interval: None,
            profile_accumulate: false,
            profile_samples: vec![0; procedure_count],
            profile_invocations: vec![0; procedure_count],
            profile_locations: BTreeMap::new(),
            native_host_requests: BTreeMap::new(),
            native_intrinsic_counts: [0; rustydream_jit::NATIVE_RUNTIME_HELPER_COUNT],
            ordinary_effectful_invocations: 0,
            ordinary_resume_allocations: 0,
            native_continuation_allocations: 0,
            native_initial_field_cache: RefCell::new(HashMap::new()),
            native_tuple_projection_layouts,
            runtime: Arc::new(runtime::NoGeneratedRuntime),
            random_state: 0x4d59_5df4_d0f3_3173,
            dm_world: None,
            world_params: DmList::associative(Vec::new()),
            empty_args_list: DmList::new(Vec::new()),
            global_vars: DmList::global_vars(
                global_slots,
                Vec::new(),
                reference_counts.0,
                global_revision.clone(),
            ),
            global_revision,
            native_global_revision: 0,
            native_global_payloads: vec![0.0; global_count],
            native_global_tags: vec![
                rustydream_jit::encode_native_value(
                    rustydream_jit::NativeValue::Null,
                )
                .1;
                global_count
            ],
            savefile_root: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            savefile_backings: BTreeMap::new(),
            next_temporary_savefile: 0,
            atom_type: None,
            next_prompt_id: 0,
            pending_prompts: BTreeMap::new(),
            interface_controls: BTreeMap::new(),
            interface_template_controls: BTreeMap::new(),
            initial_reference_fields: BTreeMap::new(),
            native_type_cache: BTreeMap::new(),
            native_proc_cache: BTreeMap::new(),
            native_parent_proc_cache: BTreeMap::new(),
            semantic_lookup_epoch: 1,
            semantic_proc_cache: inline_cache::InlineCache::default(),
            semantic_field_cache: RefCell::new(inline_cache::InlineCache::default()),
            object_vars: RefCell::new(HashMap::new()),
            native_list_handles: RefCell::new(HashMap::new()),
            native_value_handles: RefCell::new(HashMap::new()),
            next_native_value_handle: Cell::new(1),
            native_handle_reclaim_countdown: 0,
            deferred_lattice_overlays: BTreeMap::new(),
            animated_entities: BTreeSet::new(),
            world_dimensions: [0; 3],
        })
    }

    fn interface_owner(&self, recipient: &DmValue) -> Option<Entity> {
        let DmValue::Entity(entity) = recipient else {
            return None;
        };
        if !self.world.entities().contains(*entity) {
            return None;
        }
        Some(
            self.world
                .get::<DmMobClient>(*entity)
                .map_or(*entity, |link| link.0),
        )
    }

    fn record_browse_control(&mut self, recipient: &DmValue, options: &str) {
        let Some(owner) = self.interface_owner(recipient) else {
            return;
        };
        let properties = parse_interface_parameters(options);
        let Some(control) = properties
            .get("window")
            .filter(|id| !id.is_empty())
            .cloned()
        else {
            return;
        };
        let state = self
            .interface_controls
            .entry(owner)
            .or_default()
            .entry(control)
            .or_default();
        state.kind = "BROWSER".into();
        state.properties.extend(properties);
        state.properties.insert("type".into(), "BROWSER".into());
    }

    pub(crate) fn record_winset_control(
        &mut self,
        recipient: &DmValue,
        control: &str,
        parameters: &str,
    ) {
        let Some(owner) = self.interface_owner(recipient) else {
            return;
        };
        let properties = parse_interface_parameters(parameters);
        if control.is_empty() {
            return;
        }
        let state = self
            .interface_controls
            .entry(owner)
            .or_default()
            .entry(control.to_owned())
            .or_default();
        if let Some(kind) = properties.get("type") {
            state.kind = kind.to_ascii_uppercase();
        }
        state.properties.extend(properties);
    }

    pub(crate) fn record_winclone_control(
        &mut self,
        recipient: &DmValue,
        template: &str,
        clone: &str,
    ) {
        let Some(owner) = self.interface_owner(recipient) else {
            return;
        };
        let Some(template_state) = self
            .interface_controls
            .get(&owner)
            .and_then(|controls| controls.get(template))
            .or_else(|| self.interface_template_controls.get(template))
            .cloned()
        else {
            return;
        };
        self.interface_controls
            .entry(owner)
            .or_default()
            .insert(clone.to_owned(), template_state);
    }

    pub(crate) fn interface_exists(&self, recipient: &DmValue, control: &str) -> String {
        self.interface_owner(recipient)
            .and_then(|owner| self.interface_controls.get(&owner))
            .and_then(|controls| controls.get(control))
            .or_else(|| self.interface_template_controls.get(control))
            .map(|state| state.kind.clone())
            .unwrap_or_default()
    }

    pub(crate) fn interface_get(
        &self,
        recipient: &DmValue,
        control_ids: &str,
        query: &str,
    ) -> String {
        if control_ids.trim().is_empty() {
            return (query.trim() == "hwmode")
                .then_some("true")
                .unwrap_or("")
                .into();
        }
        let Some(owner) = self.interface_owner(recipient) else {
            return String::new();
        };
        let controls = self.interface_controls.get(&owner);
        let ids: Vec<_> = control_ids
            .split(';')
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .collect();
        let queries: Vec<_> = query
            .split(';')
            .map(str::trim)
            .filter(|property| !property.is_empty())
            .collect();
        let get = |id: &str, property: &str| {
            let raw_property = property.split_once(" as ").map_or(property, |pair| pair.0);
            controls
                .and_then(|controls| controls.get(id))
                .or_else(|| self.interface_template_controls.get(id))
                .and_then(|state| {
                    (raw_property == "type")
                        .then_some(state.kind.as_str())
                        .or_else(|| state.properties.get(raw_property).map(String::as_str))
                })
                .unwrap_or("")
        };
        if ids.len() == 1 && queries.len() <= 1 {
            return queries
                .first()
                .map_or("", |property| get(ids[0], property))
                .into();
        }
        if ids.len() == 1 {
            return queries
                .iter()
                .map(|property| format!("{property}={}", get(ids[0], property)))
                .collect::<Vec<_>>()
                .join(";");
        }
        ids.iter()
            .map(|id| format!("{id}.{query}={}", get(id, query)))
            .collect::<Vec<_>>()
            .join(";")
    }

    pub fn with_runtime(
        module: mir::Module,
        runtime: impl GeneratedRuntime,
    ) -> Result<Self, EcsVmError> {
        Self::new(module)?.install_runtime(runtime)
    }

    pub fn with_runtime_optimized(
        module: mir::Module,
        runtime: impl GeneratedRuntime,
    ) -> Result<Self, EcsVmError> {
        Self::new_optimized(module)?.install_runtime(runtime)
    }

    pub fn with_runtime_optimized_full_native(
        module: mir::Module,
        runtime: impl GeneratedRuntime,
    ) -> Result<Self, EcsVmError> {
        Self::new_optimized_full_native(module)?.install_runtime(runtime)
    }

    pub fn with_runtime_optimized_full_native_and_analysis(
        module: mir::Module,
        analysis: rustydream_ir::analysis::ModuleAnalysis,
        runtime: impl GeneratedRuntime,
    ) -> Result<Self, EcsVmError> {
        Self::new_optimized_full_native_with_analysis(module, analysis)?.install_runtime(runtime)
    }

    pub fn with_runtime_optimized_full_native_analysis_and_lowering(
        module: mir::Module,
        analysis: rustydream_ir::analysis::ModuleAnalysis,
        lowering: rustydream_jit::NativeLoweringCache,
        runtime: impl GeneratedRuntime,
    ) -> Result<Self, EcsVmError> {
        Self::new_optimized_full_native_with_analysis_and_lowering(module, analysis, lowering)?
            .install_runtime(runtime)
    }

    fn install_runtime(mut self, runtime: impl GeneratedRuntime) -> Result<Self, EcsVmError> {
        let vm = &mut self;
        vm.runtime = Arc::new(runtime);
        vm.semantic_lookup_epoch = vm.semantic_lookup_epoch.wrapping_add(1);
        vm.semantic_proc_cache.invalidate();
        vm.semantic_field_cache.get_mut().invalidate();
        vm.native_initial_field_cache.get_mut().clear();
        vm.interface_template_controls = vm
            .runtime
            .initial_interface()
            .map(|interface| parse_dmf_controls(&interface))
            .unwrap_or_default();
        vm.atom_type = match vm
            .runtime
            .resolve_type_query(&rustydream_native_core::TypeQuery::Path("/atom".into()))
        {
            rustydream_native_core::ResolvedTypeQuery::Type(type_id) => Some(type_id),
            _ => None,
        };
        if let Some(root) = vm.runtime.sandbox_root() {
            vm.set_savefile_root(root)?;
        }
        {
            let slots = vm.world.resource::<DmGlobals>().0.0.clone();
            vm.runtime.initialize_globals(&mut slots.write())?;
            let names = vm
                .runtime
                .global_names()
                .into_iter()
                .map(|(name, id)| (name, id as usize))
                .collect();
            let reference_counts = vm.world.resource::<DmReferenceCounts>().0.clone();
            for value in slots.read().iter() {
                adjust_persistent_value_roots(&reference_counts, None, Some(value));
            }
            vm.global_revision.fetch_add(1, Ordering::Release);
            vm.global_vars =
                DmList::global_vars(slots, names, reference_counts, vm.global_revision.clone());
            vm.refresh_native_global_mirror();
        }
        Ok(self)
    }

    pub fn world(&self) -> &World {
        &self.world
    }
    pub fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }

    pub(crate) fn load_type_global(&self, type_id: u32, name: &str) -> Result<DmValue, EcsVmError> {
        let slot = self
            .runtime
            .type_global_id(type_id, name)
            .ok_or_else(|| EcsVmError::UnknownField(name.into()))?;
        self.world
            .resource::<DmGlobals>()
            .0
            .get(slot as usize)
            .0
            .ok_or_else(|| EcsVmError::UnknownField(name.into()))
    }

    pub fn drain_output_events(&self) -> Vec<DmOutputEvent> {
        self.runtime.drain_output_events()
    }

    pub fn drain_ui_events(&self) -> Vec<DmUiEvent> {
        self.runtime.drain_ui_events()
    }

    pub fn drain_background_failures(&mut self) -> Vec<String> {
        self.background_failures.drain(..).collect()
    }

    pub fn drain_runtime_errors(&mut self) -> Vec<String> {
        self.runtime_errors.drain(..).collect()
    }

    pub fn resume_prompt(&mut self, prompt_id: u32, value: DmValue) -> Result<(), EcsVmError> {
        let (fiber, return_to) = self.pending_prompts.remove(&prompt_id).ok_or_else(|| {
            EcsVmError::Unsupported(format!("unknown or completed prompt id {prompt_id}"))
        })?;
        let mut entity = self
            .world
            .get_entity_mut(fiber)
            .map_err(|_| EcsVmError::InvalidEntity(fiber))?;
        let waiting = entity
            .get::<MirFiber>()
            .is_some_and(|fiber| fiber.state == FiberState::WaitingForInput(prompt_id));
        if !waiting {
            return Err(EcsVmError::Unsupported(format!(
                "fiber {fiber:?} is not waiting for prompt {prompt_id}"
            )));
        }
        let mut frames = entity
            .take::<SuspendedFrames>()
            .ok_or_else(|| EcsVmError::Unsupported("prompt fiber has no suspended stack".into()))?
            .0;
        if let Some(return_to) = return_to {
            frames
                .last_mut()
                .ok_or_else(|| EcsVmError::Unsupported("prompt fiber has no active frame".into()))?
                .values
                .insert(return_to, value.clone());
        }
        drop(entity);
        if let Some(frame) = frames.last_mut() {
            self.complete_frame_full_instruction(frame, return_to.is_some().then_some(&value))?;
        }
        let mut entity = self
            .world
            .get_entity_mut(fiber)
            .map_err(|_| EcsVmError::InvalidEntity(fiber))?;
        entity.insert(SuspendedFrames(frames));
        entity.get_mut::<MirFiber>().unwrap().state = FiberState::Ready;
        self.ready_fibers.push_back(fiber);
        Ok(())
    }

    pub fn world_entity(&self) -> Option<Entity> {
        self.dm_world
    }

    pub fn display_value(&self, value: &DmValue) -> String {
        self.stringify(value)
    }

    fn with_object_vars<T>(
        &self,
        entity: Entity,
        operation: impl FnOnce(&DmObjectVars) -> T,
    ) -> Result<T, EcsVmError> {
        if !self.world.entities().contains(entity) {
            return Err(EcsVmError::InvalidEntity(entity));
        }
        let mut object_vars = self.object_vars.borrow_mut();
        let vars = object_vars
            .entry(entity)
            .or_insert_with(|| DmObjectVars::new(entity));
        Ok(operation(vars))
    }

    pub fn entity_verbs(&self, entity: Entity) -> Result<Vec<DmVerbInfo>, EcsVmError> {
        let type_id = runtime::entity_type(&self.world, entity)?;
        let procedures = self
            .with_object_vars(entity, |vars| vars.verbs(self.runtime.as_ref(), type_id))?
            .values();
        Ok(procedures
            .into_iter()
            .filter_map(|value| match value {
                DmValue::Procedure(procedure) => Some(procedure),
                _ => None,
            })
            .filter_map(|procedure| self.runtime.verb_info(procedure))
            .collect())
    }

    /// Set the project root used by DM savefiles. Every named path is resolved
    /// by `rustydream-savefile` beneath this canonical directory; absolute
    /// paths, parent traversal, and symlink escapes are rejected.
    pub fn set_savefile_root(&mut self, root: impl AsRef<Path>) -> Result<(), EcsVmError> {
        if self
            .world
            .query::<&DmSavefile>()
            .iter(&self.world)
            .next()
            .is_some()
        {
            return Err(EcsVmError::Savefile(
                "cannot change the savefile sandbox while handles are live".into(),
            ));
        }
        let root = root.as_ref().canonicalize().map_err(savefile_error)?;
        if !root.is_dir() {
            return Err(EcsVmError::Savefile(format!(
                "savefile sandbox is not a directory: {}",
                root.display()
            )));
        }
        self.savefile_root = root;
        self.savefile_backings.clear();
        Ok(())
    }

    /// Configure the associative `/world.params` list installed on world
    /// allocation. The default is an empty list, matching a server launched
    /// without command-line parameters.
    pub fn set_world_params(
        &mut self,
        params: impl IntoIterator<Item = (String, String)>,
    ) -> Result<(), EcsVmError> {
        if self.dm_world.is_some() {
            return Err(EcsVmError::Unsupported(
                "world params must be configured before /world allocation".into(),
            ));
        }
        self.world_params = DmList::associative(
            params
                .into_iter()
                .map(|(key, value)| (DmValue::String(key), DmValue::String(value)))
                .collect(),
        );
        Ok(())
    }

    pub fn set_instruction_budget(&mut self, budget: usize) {
        self.instruction_budget = budget;
    }

    pub fn native_compiled_count(&self) -> usize {
        self.native_tier.compiled_count()
    }

    pub fn native_region_count(&self) -> usize {
        self.native_tier.stats().regions_compiled
    }

    pub fn set_scheduler_quantum(&mut self, quantum: usize) {
        self.scheduler_quantum = quantum.max(1);
    }

    pub fn set_scheduler_wall_slice(&mut self, slice: Duration) {
        self.scheduler_wall_slice = slice.max(Duration::from_micros(1));
    }

    pub fn set_scheduler_tick_duration(&mut self, duration: Duration) {
        self.scheduler_tick_duration = duration.max(Duration::from_micros(1));
        self.scheduler_tick_accounting = true;
    }

    pub fn scheduler_tick(&self) -> u64 {
        self.world.resource::<DmClock>().0
    }

    pub fn world_time(&self) -> u64 {
        self.world.resource::<DmWorldTime>().deciseconds()
    }

    /// Begin advancing `/world.time` at the live-world publication boundary.
    /// Calling this again does not reset an already-running world.
    pub fn start_world_time(&mut self) {
        self.world.resource_mut::<DmWorldTime>().running = true;
    }

    /// Compact snapshot of runnable/sleeping MIR fibers for live-server health
    /// diagnostics. Entries are ordered by the scheduler queue.
    pub fn scheduler_fiber_diagnostics(&self, limit: usize) -> Vec<String> {
        let now = self.scheduler_tick();
        self.world
            .iter_entities()
            .filter_map(|entity_ref| {
                let entity = entity_ref.id();
                let fiber = entity_ref.get::<MirFiber>()?;
                let execution = entity_ref.get::<FiberExecution>()?;
                let frames = entity_ref.get::<SuspendedFrames>();
                let (top_id, top_name, block, instruction, depth, enumerators) = frames
                    .and_then(|frames| {
                        frames.0.last().map(|frame| {
                            let enumerators = frame
                                .enumerators
                                .iter()
                                .map(|(id, (values, index))| {
                                    format!("{id}:{index}/{}", values.len())
                                })
                                .collect::<Vec<_>>()
                                .join(",");
                            (
                                frame.procedure_id,
                                frame.procedure.name.as_str(),
                                frame.block_id,
                                frame.instruction,
                                frames.0.len(),
                                enumerators,
                            )
                        })
                    })
                    .unwrap_or_else(|| {
                        let name = self
                            .procedure(fiber.procedure)
                            .map(|procedure| procedure.name.as_str())
                            .unwrap_or("<unknown>");
                        (fiber.procedure, name, BlockId(0), 0, 0, String::new())
                    });
                Some(format!(
                    "fiber={entity:?} root={} top={top_id}:{top_name} block={block:?} instruction={instruction} depth={depth} enums=[{enumerators}] state={:?} wake={} now={now}",
                    fiber.procedure, fiber.state, execution.wake_tick
                ))
            })
            .take(limit)
            .collect()
    }

    pub fn set_execution_timeout(&mut self, timeout: Option<Duration>) {
        self.execution_timeout = timeout;
    }

    pub fn set_progress_interval(&mut self, interval: Option<usize>) {
        self.progress_interval = interval.filter(|interval| *interval > 0);
    }

    /// Sample active MIR procedures with negligible overhead compared with an
    /// exact per-instruction map. Invocation counts remain exact while enabled.
    pub fn set_profile_interval(&mut self, interval: Option<usize>) {
        self.profile_interval = interval.filter(|interval| *interval > 0);
    }

    /// Retain samples across root invocations and scheduler passes. This is
    /// useful for whole-boot and steady-state profiling; the default preserves
    /// the per-invocation profile API used by focused diagnostics.
    pub fn set_profile_accumulate(&mut self, accumulate: bool) {
        self.profile_accumulate = accumulate;
    }

    pub fn set_native_region_min_instructions(&mut self, minimum: usize) {
        self.native_region_min_instructions = minimum.max(1);
    }

    /// Enable the complete native-owned driver for differential tests.
    pub fn set_full_native_enabled(&mut self, enabled: bool) {
        self.native_full_enabled = enabled;
        if enabled {
            self.native_regions_enabled = false;
        }
    }

    /// Lifetime execution counters are monotonic across root invocations and
    /// scheduler turns, making phase-level runtime measurements independent of
    /// the per-invocation deadline/profiling clock.
    pub fn lifetime_instruction_counts(&self) -> (u64, u64) {
        (
            self.lifetime_mir_instructions,
            self.lifetime_native_safepoints,
        )
    }

    pub fn native_activation_counts(&self) -> (u64, u64) {
        (
            self.ordinary_effectful_invocations,
            self.native_continuation_allocations,
        )
    }

    pub fn native_continuation_allocation_counts(&self) -> (u64, u64) {
        (
            self.ordinary_resume_allocations,
            self.native_continuation_allocations,
        )
    }

    /// Retained identity handles used by legacy native intervals. Full native
    /// host-only continuations must not grow these counts per instruction.
    pub fn native_handle_counts(&self) -> (usize, usize) {
        (
            self.native_list_handles.borrow().len(),
            self.native_value_handles.borrow().len(),
        )
    }

    /// Diagnostic size of persisted native suspension state:
    /// `(continuations, dense_slots, sparse_live_spills)`.
    pub fn native_suspension_storage_counts(&mut self) -> (usize, usize, usize) {
        let mut continuations = 0;
        let mut dense_slots = 0;
        let mut sparse_spills = 0;
        let mut query = self.world.query::<&SuspendedFrames>();
        for suspended in query.iter(&self.world) {
            for frame in &suspended.0 {
                if let Some(continuation) = &frame.full_native_continuation {
                    continuations += 1;
                    dense_slots += continuation.native_slots.len();
                    sparse_spills += continuation.spills.iter().flatten().count();
                }
            }
        }
        (continuations, dense_slots, sparse_spills)
    }

    /// Reclaim native transport identities which are no longer reachable from
    /// a suspended continuation. Canonical DM values own their list/opaque
    /// payloads; these maps are only a bridge for compact values resident in
    /// generated code, so tracing native frame state is both sufficient and
    /// substantially cheaper than retaining every identity ever transported.
    fn reclaim_native_handles(&mut self, force: bool) {
        if !self.native_full_enabled {
            return;
        }
        if !force && self.native_handle_reclaim_countdown != 0 {
            self.native_handle_reclaim_countdown -= 1;
            return;
        }
        self.native_handle_reclaim_countdown = 1_023;

        fn retain_value(
            value: rustydream_jit::NativeValue,
            lists: &mut BTreeSet<u64>,
            opaque: &mut BTreeSet<u64>,
        ) {
            match value {
                rustydream_jit::NativeValue::List(id)
                | rustydream_jit::NativeValue::AssociativeList(id) => {
                    lists.insert(id);
                }
                rustydream_jit::NativeValue::Opaque(id) if id != 0 => {
                    opaque.insert(id);
                }
                _ => {}
            }
        }

        fn retain_continuation(
            continuation: &rustydream_jit::NativeContinuation,
            lists: &mut BTreeSet<u64>,
            opaque: &mut BTreeSet<u64>,
        ) {
            for value in continuation
                .tagged_arguments
                .iter()
                .copied()
                .chain(continuation.spills.iter().copied().flatten())
                .chain(continuation.locals.iter().copied().flatten())
                .chain(continuation.resident_roots.iter().copied())
            {
                retain_value(value, lists, opaque);
            }
        }

        fn retain_frame(
            frame: &ExecutionFrame,
            lists: &mut BTreeSet<u64>,
            opaque: &mut BTreeSet<u64>,
        ) {
            for value in frame.full_native_arguments.iter().copied() {
                retain_value(value, lists, opaque);
            }
            if let Some(continuation) = &frame.native_continuation {
                retain_continuation(continuation, lists, opaque);
            }
            if let Some(continuation) = &frame.full_native_continuation {
                retain_continuation(continuation, lists, opaque);
            }
            for inline in &frame.full_native_inline_frames {
                retain_frame(inline, lists, opaque);
            }
        }

        let mut live_lists = BTreeSet::new();
        let mut live_opaque = BTreeSet::new();
        {
            let mut query = self.world.query::<&SuspendedFrames>();
            for frames in query.iter(&self.world) {
                for frame in &frames.0 {
                    retain_frame(frame, &mut live_lists, &mut live_opaque);
                }
            }
        }
        // The packed global mirror is itself a native root. A list or opaque
        // identity can remain globally reachable even when no continuation is
        // suspended at the collection boundary.
        for (&payload, &tag) in self
            .native_global_payloads
            .iter()
            .zip(&self.native_global_tags)
        {
            if let Some(value) = rustydream_jit::decode_native_value(payload, tag) {
                retain_value(value, &mut live_lists, &mut live_opaque);
            }
        }
        self.native_list_handles
            .borrow_mut()
            .retain(|id, _| live_lists.contains(id));
        self.native_value_handles
            .borrow_mut()
            .retain(|id, _| live_opaque.contains(id));
    }

    pub fn entity_count(&self) -> u32 {
        self.world.entities().len()
    }

    pub fn entity_diagnostics(&self) -> (usize, usize, usize, usize, usize) {
        let mut live = 0;
        let mut fibers = 0;
        let mut ready = 0;
        let mut sleeping = 0;
        let mut complete = 0;
        let now = self.world.resource::<DmClock>().0;
        for entity in self.world.iter_entities() {
            live += 1;
            if let Some(fiber) = entity.get::<MirFiber>() {
                fibers += 1;
                match fiber.state {
                    FiberState::Ready => {
                        if entity
                            .get::<FiberExecution>()
                            .is_some_and(|execution| execution.wake_tick > now)
                        {
                            sleeping += 1;
                        } else {
                            ready += 1;
                        }
                    }
                    FiberState::Complete(_) | FiberState::Failed(_) => complete += 1,
                    FiberState::WaitingForInput(_) => {}
                }
            }
        }
        (live, fibers, ready, sleeping, complete)
    }

    pub fn largest_entity_type_populations(&self, limit: usize) -> Vec<(u32, String, usize)> {
        let mut counts = BTreeMap::<u32, usize>::new();
        for entity in self.world.iter_entities() {
            if let Some(identity) = entity.get::<DmIdentity>() {
                *counts.entry(identity.type_id).or_default() += 1;
            }
        }
        let mut counts = counts
            .into_iter()
            .map(|(type_id, count)| {
                (
                    type_id,
                    self.runtime
                        .type_path(type_id)
                        .unwrap_or_else(|| "<unknown>".into()),
                    count,
                )
            })
            .collect::<Vec<_>>();
        counts.sort_unstable_by_key(|(_, _, count)| std::cmp::Reverse(*count));
        counts.truncate(limit);
        counts
    }

    pub fn execution_profile(&self) -> Vec<(u32, String, u64, u64)> {
        let mut rows: Vec<_> = self
            .prepared_procedures
            .iter()
            .enumerate()
            .filter_map(|(index, procedure)| {
                let samples = *self.profile_samples.get(index)?;
                let invocations = *self.profile_invocations.get(index)?;
                (samples != 0 || invocations != 0)
                    .then(|| (procedure.id, procedure.name.clone(), samples, invocations))
            })
            .collect();
        rows.sort_unstable_by_key(|(_, _, samples, _)| std::cmp::Reverse(*samples));
        rows
    }

    /// Sampled MIR locations for resolving a hot procedure down to the
    /// particular loop or operation responsible for its cost.
    pub fn execution_location_profile(&self) -> Vec<(u32, String, usize, usize, u32, String, u64)> {
        let mut rows: Vec<_> = self
            .profile_locations
            .iter()
            .filter_map(
                |(&(procedure_id, block_index, instruction_index), &samples)| {
                    let procedure = self.prepared_procedure(procedure_id).ok()?;
                    let instruction = procedure
                        .blocks
                        .get(block_index)?
                        .instructions
                        .get(instruction_index)?;
                    Some((
                        procedure_id,
                        procedure.name.clone(),
                        block_index,
                        instruction_index,
                        instruction.span.start,
                        format!("{:?}", instruction.operation),
                        samples,
                    ))
                },
            )
            .collect();
        rows.sort_unstable_by_key(|row| std::cmp::Reverse(row.6));
        rows
    }

    pub fn native_host_request_profile(&self) -> Vec<(String, u64)> {
        let mut rows = self
            .native_host_requests
            .iter()
            .map(|(operation, count)| (operation.clone(), *count))
            .collect::<Vec<_>>();
        rows.sort_unstable_by_key(|row| std::cmp::Reverse(row.1));
        rows
    }

    pub fn native_intrinsic_profile(&self) -> Vec<(String, u64)> {
        let names = [
            "terminator",
            "load_local",
            "store_local",
            "load_global",
            "load_index",
            "load_field",
            "store_global",
            "store_index",
            "store_field",
            "binary",
            "unary",
            "create_list",
            "tuple_element",
            "format_string",
            "discard",
            "constant",
            "call",
            "peek_reference",
        ];
        let mut rows = self
            .native_intrinsic_counts
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, count)| *count != 0)
            .map(|(helper, count)| {
                let name = match helper {
                    rustydream_jit::NATIVE_HELPER_DIRECT_LOAD_GLOBAL => {
                        "direct_load_global".to_owned()
                    }
                    rustydream_jit::NATIVE_HELPER_DIRECT_STORE_GLOBAL => {
                        "direct_store_global".to_owned()
                    }
                    rustydream_jit::NATIVE_HELPER_DIRECT_LOAD_FIELD => {
                        "direct_load_field".to_owned()
                    }
                    rustydream_jit::NATIVE_HELPER_DIRECT_STORE_FIELD => {
                        "direct_store_field".to_owned()
                    }
                    rustydream_jit::NATIVE_HELPER_DIRECT_LOAD_INDEX => {
                        "direct_load_index".to_owned()
                    }
                    rustydream_jit::NATIVE_HELPER_DIRECT_STORE_INDEX => {
                        "direct_store_index".to_owned()
                    }
                    rustydream_jit::NATIVE_HELPER_DIRECT_ENUMERATE => "direct_enumerate".to_owned(),
                    rustydream_jit::NATIVE_HELPER_DIRECT_ENUMERATE_ASSOC => {
                        "direct_enumerate_assoc".to_owned()
                    }
                    rustydream_jit::NATIVE_HELPER_DIRECT_DEREFERENCE_FIELD => {
                        "direct_dereference_field".to_owned()
                    }
                    rustydream_jit::NATIVE_HELPER_DIRECT_LIST_CONTAINS => {
                        "direct_list_contains".to_owned()
                    }
                    rustydream_jit::NATIVE_HELPER_DIRECT_CREATE_LIST => {
                        "direct_create_list".to_owned()
                    }
                    rustydream_jit::NATIVE_HELPER_DIRECT_LENGTH => "direct_length".to_owned(),
                    rustydream_jit::NATIVE_HELPER_ORDINARY_CREATE_LIST => {
                        "ordinary_create_list".to_owned()
                    }
                    rustydream_jit::NATIVE_HELPER_ORDINARY_BINARY => "ordinary_binary".to_owned(),
                    rustydream_jit::NATIVE_HELPER_ORDINARY_UNARY => "ordinary_unary".to_owned(),
                    rustydream_jit::NATIVE_HELPER_DIRECT_CREATE_OBJECT => {
                        "direct_create_object".to_owned()
                    }
                    rustydream_jit::NATIVE_HELPER_DIRECT_INITIAL_FIELD => {
                        "direct_initial_field".to_owned()
                    }
                    rustydream_jit::NATIVE_HELPER_DIRECT_CREATE_ASSOC_LIST => {
                        "direct_create_assoc_list".to_owned()
                    }
                    rustydream_jit::NATIVE_HELPER_DIRECT_STORE_REFERENCE => {
                        "direct_store_reference".to_owned()
                    }
                    rustydream_jit::NATIVE_HELPER_DIRECT_APPEND_REFERENCE => {
                        "direct_append_reference".to_owned()
                    }
                    rustydream_jit::NATIVE_HELPER_DIRECT_GLOBAL_VARS => {
                        "direct_global_vars".to_owned()
                    }
                    rustydream_jit::NATIVE_HELPER_DIRECT_PICK => "direct_pick".to_owned(),
                    rustydream_jit::NATIVE_HELPER_DIRECT_DEREFERENCE_INDEX => {
                        "direct_dereference_index".to_owned()
                    }
                    rustydream_jit::NATIVE_HELPER_DIRECT_LOAD_LOCAL => {
                        "direct_load_local".to_owned()
                    }
                    rustydream_jit::NATIVE_HELPER_DIRECT_STORE_LOCAL => {
                        "direct_store_local".to_owned()
                    }
                    rustydream_jit::NATIVE_HELPER_ORDINARY_FORMAT_STRING => {
                        "ordinary_format_string".to_owned()
                    }
                    rustydream_jit::NATIVE_HELPER_ORDINARY_CAPTURE_SAFEPOINT => {
                        "ordinary_capture_safepoint".to_owned()
                    }
                    _ => names.get(helper).map_or_else(
                        || {
                            format!(
                                "opendream_{:02x}",
                                helper
                                    .saturating_sub(rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE)
                            )
                        },
                        |name| (*name).to_owned(),
                    ),
                };
                (name, count)
            })
            .collect::<Vec<_>>();
        rows.sort_unstable_by_key(|row| std::cmp::Reverse(row.1));
        rows
    }

    fn flush_appearance_dirty(&mut self) {
        if !self
            .world
            .resource::<AppearanceDirtyAny>()
            .0
            .swap(false, Ordering::AcqRel)
        {
            return;
        }
        let dirty = std::mem::take(
            &mut *self
                .world
                .resource::<AppearanceDirtyQueue>()
                .0
                .lock()
                .expect("appearance dirty queue lock poisoned"),
        );
        for entity in dirty {
            if self
                .world
                .get::<DmAppearanceLists>(entity)
                .is_some_and(|appearance| appearance.dirty.swap(false, Ordering::AcqRel))
            {
                self.runtime.mark_appearance_dirty(&mut self.world, entity);
            }
        }
    }

    fn is_savefile_type(&self, type_id: u32) -> bool {
        matches!(
            self.runtime.resolve_type_query(&rustydream_native_core::TypeQuery::Path("/savefile".into())),
            rustydream_native_core::ResolvedTypeQuery::Type(savefile_type)
                if self.runtime.is_subtype(type_id, savefile_type)
        )
    }

    fn value_is_subtype(&self, value: &DmValue, expected: u32) -> Result<bool, EcsVmError> {
        let actual = match value {
            // A deleted datum is null from DM's point of view. Stale handles
            // can remain in suspended frames until their next bytecode read.
            DmValue::Entity(entity) => self
                .world
                .get::<DmIdentity>(*entity)
                .map(|identity| identity.type_id),
            DmValue::List(_) | DmValue::AssociativeList(_) => match self
                .runtime
                .resolve_type_query(&rustydream_native_core::TypeQuery::Path("/list".into()))
            {
                rustydream_native_core::ResolvedTypeQuery::Type(type_id) => Some(type_id),
                _ => None,
            },
            _ => None,
        };
        Ok(actual.is_some_and(|actual| self.runtime.is_subtype(actual, expected)))
    }

    fn attach_savefile(&mut self, entity: Entity, arguments: &[DmValue]) -> Result<(), EcsVmError> {
        let requested = match arguments.first().unwrap_or(&DmValue::Null) {
            DmValue::String(path) | DmValue::ResourcePath(path) => path.clone(),
            _ => String::new(),
        };
        let temporary = requested.is_empty();
        let relative = if temporary {
            let sequence = self.next_temporary_savefile;
            self.next_temporary_savefile = self.next_temporary_savefile.wrapping_add(1);
            format!(".rustydream-savefiles/temp-{sequence:016x}.sav")
        } else {
            requested
        };
        let registry_key = relative.clone();
        let backing = match self
            .savefile_backings
            .get(&registry_key)
            .and_then(Weak::upgrade)
        {
            Some(backing) => backing,
            None => {
                let primary = Savefile::open(
                    &self.savefile_root,
                    Path::new(&relative),
                    SavefileLimits::default(),
                );
                let savefile = match primary {
                    Ok(savefile) => savefile,
                    Err(primary_error) => {
                        let sidecar = savefile_sidecar_path(Path::new(&relative));
                        let sidecar_is_safe = sidecar.components().all(|component| {
                            matches!(
                                component,
                                std::path::Component::Normal(_) | std::path::Component::CurDir
                            )
                        });
                        // A BYOND binary savefile is opaque to the portable
                        // JSON backend. Preserve it byte-for-byte and create
                        // (or reopen) an adjacent RustyDream sidecar instead.
                        if sidecar_is_safe && self.savefile_root.join(&relative).is_file() {
                            Savefile::open(&self.savefile_root, &sidecar, SavefileLimits::default())
                                .map_err(savefile_error)?
                        } else {
                            return Err(EcsVmError::Savefile(format!(
                                "opening savefile {relative:?} beneath {} failed: {primary_error}",
                                self.savefile_root.display()
                            )));
                        }
                    }
                };
                let backing = Arc::new(Mutex::new(savefile));
                self.savefile_backings
                    .insert(registry_key, Arc::downgrade(&backing));
                backing
            }
        };
        let temporary_path = temporary.then(|| self.savefile_root.join(&relative));
        self.world.entity_mut(entity).insert(DmSavefile {
            state: Arc::new(Mutex::new(DmSavefileState {
                backing,
                name: relative,
                current_dir: "/".into(),
                eof: false,
                temporary_path,
            })),
        });
        Ok(())
    }

    fn allocate_for_construction(
        &mut self,
        type_id: u32,
        arguments: &[DmValue],
    ) -> Result<Entity, EcsVmError> {
        // The DM-visible vars facade is materialized lazily on first access;
        // identity is the only universal object component.
        let entity = self.world.spawn(DmIdentity { type_id }).id();
        if let Err(error) = self
            .runtime
            .initialize_entity(&mut self.world, entity, type_id)
        {
            self.runtime.remove_entity(entity);
            self.world.despawn(entity);
            return Err(error);
        }
        if let Err(error) = self.track_runtime_field_roots(entity, type_id, true) {
            self.runtime.remove_entity(entity);
            self.world.despawn(entity);
            return Err(error);
        }
        let dirty_any = self.world.resource::<AppearanceDirtyAny>().0.clone();
        let dirty_queue = self.world.resource::<AppearanceDirtyQueue>().0.clone();
        if let Some(appearance) = appearance_lists(
            self.runtime.as_ref(),
            type_id,
            entity,
            dirty_any,
            dirty_queue,
        ) {
            self.world.entity_mut(entity).insert(appearance);
        }
        if self.is_savefile_type(type_id) {
            if let Err(error) = self.attach_savefile(entity, arguments) {
                let _ = self.track_runtime_field_roots(entity, type_id, false);
                self.runtime.remove_entity(entity);
                self.world.despawn(entity);
                return Err(error);
            }
        }
        if matches!(
            self.runtime.resolve_type_query(&rustydream_native_core::TypeQuery::Path("/world".into())),
            rustydream_native_core::ResolvedTypeQuery::Type(world_type) if world_type == type_id
        ) {
            if self
                .runtime
                .visible_field_names(type_id)
                .iter()
                .any(|name| name == "params")
            {
                if let Err(error) =
                    self.store_field(entity, "params", DmValue::List(self.world_params.clone()))
                {
                    let _ = self.track_runtime_field_roots(entity, type_id, false);
                    self.world.despawn(entity);
                    return Err(error);
                }
            }
            self.dm_world = Some(entity);
        }
        if self
            .atom_type
            .is_some_and(|atom_type| self.runtime.is_subtype(type_id, atom_type))
        {
            self.world.entity_mut(entity).insert((
                map_loader::DmLocation::default(),
                map_loader::DmContents::default(),
            ));
            // Atom construction has an implicit first `loc` argument. BYOND
            // installs this containment edge before user New() runs, so both
            // New() and immediately following code observe the new atom in
            // its container's contents list.
            if let Some(DmValue::Entity(location)) = arguments.first()
                && let Err(error) =
                    map_loader::set_location(&mut self.world, entity, Some(*location))
            {
                let _ = self.track_runtime_field_roots(entity, type_id, false);
                self.world.despawn(entity);
                return Err(EcsVmError::Unsupported(format!(
                    "cannot install constructed atom location: {error}"
                )));
            }
        }
        Ok(entity)
    }

    /// Allocate a DM object and install its generated component layout.
    pub fn allocate(&mut self, type_id: u32) -> Result<Entity, EcsVmError> {
        self.allocate_for_construction(type_id, &[])
    }

    fn track_runtime_field_roots(
        &mut self,
        entity: Entity,
        type_id: u32,
        increment: bool,
    ) -> Result<(), EcsVmError> {
        fn contains_reference(value: &DmValue) -> bool {
            match value {
                DmValue::Entity(_) | DmValue::List(_) | DmValue::AssociativeList(_) => true,
                DmValue::Tuple(values) => values.iter().any(contains_reference),
                _ => false,
            }
        }
        let names = if let Some(names) = self.initial_reference_fields.get(&type_id) {
            names.clone()
        } else {
            let names = Arc::new(
                self.runtime
                    .visible_field_names(type_id)
                    .into_iter()
                    .filter(|name| {
                        self.runtime
                            .initial_field(type_id, name)
                            .as_ref()
                            .is_some_and(contains_reference)
                    })
                    .collect::<Vec<_>>(),
            );
            self.initial_reference_fields.insert(type_id, names.clone());
            names
        };
        let mut values = Vec::new();
        for name in names.iter() {
            match self.runtime.load_field(&self.world, entity, &name) {
                Ok(value) => values.push(value),
                Err(EcsVmError::UnknownField(_)) => {}
                Err(error) => return Err(error),
            }
        }
        let counts = self.world.resource::<DmReferenceCounts>().0.clone();
        for value in &values {
            if increment {
                adjust_persistent_value_roots(&counts, None, Some(value));
            } else {
                adjust_persistent_value_roots(&counts, Some(value), None);
            }
        }
        Ok(())
    }

    /// Delete a live DM entity, running its DM `Del()` override before the
    /// final ECS invalidation. Scheduler fibers are not DM entities and are
    /// intentionally rejected by this API.
    pub fn delete(&mut self, entity: Entity) -> Result<(), EcsVmError> {
        let type_id = runtime::entity_type(&self.world, entity)?;
        if self.world.get::<DmDeleting>(entity).is_some() {
            return Ok(());
        }
        self.world.entity_mut(entity).insert(DmDeleting);
        let lifecycle_result = if let Some(procedure) = self.runtime.resolve_proc(type_id, "Del", 0)
        {
            self.invoke_with_source(procedure, entity, Vec::new())
                .map(|_| ())
        } else {
            Ok(())
        };
        // Object invalidation is unconditional once `del` has begun. Errors
        // or an early return from Del do not leave a half-deleting object.
        let finalization_result = self.finalize_delete(entity);
        lifecycle_result.and(finalization_result)
    }

    fn finalize_delete(&mut self, entity: Entity) -> Result<(), EcsVmError> {
        let type_id = runtime::entity_type(&self.world, entity)?;
        if self.world.get::<map_loader::MapObjectKind>(entity)
            == Some(&map_loader::MapObjectKind::Turf)
            && let Some(position) = self.world.get::<map_loader::MapPosition>(entity).copied()
        {
            self.world
                .resource_mut::<map_loader::TurfIndex>()
                .0
                .remove(&position.world_key());
        }
        // Keep the spatial graph consistent before invalidating the entity.
        // BYOND detaches a deleted atom and anything directly contained by it;
        // leaving stale entity IDs in `contents` makes later iteration fail in
        // ways that ordinary DM deletion never does.
        if self.world.get::<map_loader::DmLocation>(entity).is_some() {
            map_loader::set_location(&mut self.world, entity, None)
                .map_err(|error| EcsVmError::Unsupported(error.to_string()))?;
        }
        let contents = self
            .world
            .get::<map_loader::DmContents>(entity)
            .map(|contents| contents.0.clone())
            .unwrap_or_default();
        for child in contents {
            if self.world.get_entity(child).is_ok()
                && self.world.get::<map_loader::DmLocation>(child).is_some()
            {
                map_loader::set_location(&mut self.world, child, None)
                    .map_err(|error| EcsVmError::Unsupported(error.to_string()))?;
            }
        }
        let savefile = self.world.get::<DmSavefile>(entity).cloned();
        if let Some(handle) = savefile {
            let (backing, temporary_path) = {
                let state = handle
                    .state
                    .lock()
                    .map_err(|_| EcsVmError::Savefile("savefile handle lock poisoned".into()))?;
                (state.backing.clone(), state.temporary_path.clone())
            };
            backing
                .lock()
                .map_err(|_| EcsVmError::Savefile("savefile backing lock poisoned".into()))?
                .flush()
                .map_err(savefile_error)?;
            if let Some(path) = temporary_path {
                match std::fs::remove_file(&path) {
                    Ok(()) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => return Err(savefile_error(error)),
                }
            }
        }
        // `/mob/Logout`'s OpenDream-provided base implementation deletes the
        // attached client. BYOND makes both built-in association fields null
        // as part of that deletion; retaining either ECS half would expose a
        // stale entity to the rest of a derived Logout/Destroy chain.
        if let Some(link) = self.world.get::<DmClientMob>(entity).copied()
            && self.world.get_entity(link.0).is_ok()
            && self.world.get::<DmMobClient>(link.0).copied() == Some(DmMobClient(entity))
        {
            self.world.entity_mut(link.0).remove::<DmMobClient>();
            adjust_world_entity_reference(&self.world, Some(link.0), None);
            adjust_world_entity_reference(&self.world, Some(entity), None);
        }
        if let Some(link) = self.world.get::<DmMobClient>(entity).copied()
            && self.world.get_entity(link.0).is_ok()
            && self.world.get::<DmClientMob>(link.0).copied() == Some(DmClientMob(entity))
        {
            self.world.entity_mut(link.0).remove::<DmClientMob>();
            adjust_world_entity_reference(&self.world, Some(link.0), None);
            adjust_world_entity_reference(&self.world, Some(entity), None);
        }
        self.track_runtime_field_roots(entity, type_id, false)?;
        self.runtime.remove_entity(entity);
        let result = self
            .world
            .despawn(entity)
            .then_some(())
            .ok_or(EcsVmError::InvalidEntity(entity));
        if result.is_ok() {
            self.object_vars.borrow_mut().remove(&entity);
        }
        if result.is_ok() && self.dm_world == Some(entity) {
            self.dm_world = None;
        }
        result
    }

    pub fn is_subtype(&self, entity: Entity, expected: u32) -> Result<bool, EcsVmError> {
        Ok(self
            .runtime
            .is_subtype(runtime::entity_type(&self.world, entity)?, expected))
    }

    pub fn runtime_is_subtype(&self, type_id: u32, expected: u32) -> bool {
        self.runtime.is_subtype(type_id, expected)
    }

    fn containing_turf(&self, mut entity: Entity) -> Result<Option<Entity>, EcsVmError> {
        let mut visited = BTreeSet::new();
        while visited.insert(entity) {
            if self.world.get::<map_loader::MapObjectKind>(entity)
                == Some(&map_loader::MapObjectKind::Turf)
            {
                return Ok(Some(entity));
            }
            let Some(location) = self.world.get::<map_loader::DmLocation>(entity) else {
                return Ok(None);
            };
            let Some(parent) = location.0 else {
                return Ok(None);
            };
            entity = parent;
        }
        Err(EcsVmError::Unsupported(format!(
            "containment cycle while resolving turf for {entity:?}"
        )))
    }

    fn get_step(&self, value: DmValue, direction: i32) -> Result<DmValue, EcsVmError> {
        let DmValue::Entity(entity) = value else {
            return Ok(DmValue::Null);
        };
        let Some(turf) = self.containing_turf(entity)? else {
            return Ok(DmValue::Null);
        };
        if direction == 0 {
            return Ok(DmValue::Entity(turf));
        }
        let Some(position) = self.world.get::<map_loader::MapPosition>(turf).copied() else {
            return Ok(DmValue::Null);
        };
        let dx = i64::from((direction & 4 != 0) as i8) - i64::from((direction & 8 != 0) as i8);
        let dy = i64::from((direction & 1 != 0) as i8) - i64::from((direction & 2 != 0) as i8);
        let dz = i64::from((direction & 16 != 0) as i8) - i64::from((direction & 32 != 0) as i8);
        let x = i64::from(position.x) + dx;
        let y = i64::from(position.y) + dy;
        let z = i64::from(position.z) + dz;
        if x < 1 || y < 1 || z < 1 {
            return Ok(DmValue::Null);
        }
        let destination = map_loader::MapPosition {
            x: x as u32,
            y: y as u32,
            z: z as u32,
            ..position
        };
        Ok(self
            .world
            .resource::<map_loader::TurfIndex>()
            .0
            .get(&destination.world_key())
            .copied()
            .map(DmValue::Entity)
            .unwrap_or(DmValue::Null))
    }

    fn get_dir(&self, from: DmValue, to: DmValue) -> Result<DmValue, EcsVmError> {
        let (DmValue::Entity(from), DmValue::Entity(to)) = (from, to) else {
            return Ok(DmValue::Number(0.0));
        };
        let (Some(from), Some(to)) = (self.containing_turf(from)?, self.containing_turf(to)?)
        else {
            return Ok(DmValue::Number(0.0));
        };
        let (Some(from), Some(to)) = (
            self.world.get::<map_loader::MapPosition>(from),
            self.world.get::<map_loader::MapPosition>(to),
        ) else {
            return Ok(DmValue::Number(0.0));
        };
        if from.z != to.z {
            return Ok(DmValue::Number(0.0));
        }
        let mut direction = 0;
        direction |= match to.x.cmp(&from.x) {
            std::cmp::Ordering::Less => 8,    // WEST
            std::cmp::Ordering::Greater => 4, // EAST
            std::cmp::Ordering::Equal => 0,
        };
        direction |= match to.y.cmp(&from.y) {
            std::cmp::Ordering::Less => 2,    // SOUTH
            std::cmp::Ordering::Greater => 1, // NORTH
            std::cmp::Ordering::Equal => 0,
        };
        Ok(DmValue::Number(direction as f64))
    }

    pub fn step_from(&self, entity: Entity, direction: i32) -> Result<DmValue, EcsVmError> {
        self.get_step(DmValue::Entity(entity), direction)
    }

    pub fn locate_turf(&self, x: u32, y: u32, z: u32) -> Option<Entity> {
        self.world
            .resource::<map_loader::TurfIndex>()
            .0
            .get(&(x, y, z))
            .copied()
    }

    pub fn world_dimensions(&self) -> [u32; 3] {
        self.world_dimensions
    }

    pub(crate) fn record_world_position(&mut self, position: map_loader::MapPosition) {
        self.world_dimensions[0] = self.world_dimensions[0].max(position.x);
        self.world_dimensions[1] = self.world_dimensions[1].max(position.y);
        self.world_dimensions[2] = self.world_dimensions[2].max(position.z);
    }

    /// Snapshot the complete rectangular world for initial client
    /// publication. Map loading guarantees every coordinate contains a turf
    /// whose `loc` is an area, so a missing link is a runtime invariant error
    /// rather than something the network layer should silently paper over.
    pub fn world_map_topology(&self) -> Result<WorldMapTopology, EcsVmError> {
        let dimensions = self.world_dimensions();
        let capacity = dimensions.into_iter().try_fold(1usize, |total, extent| {
            total
                .checked_mul(extent as usize)
                .ok_or_else(|| EcsVmError::Unsupported("world cell count overflow".into()))
        })?;
        let width = dimensions[0] as usize;
        let plane = width
            .checked_mul(dimensions[1] as usize)
            .ok_or_else(|| EcsVmError::Unsupported("world plane size overflow".into()))?;
        let mut turf_entities = vec![None; capacity];
        let mut area_entities = vec![None; capacity];
        for (&(x, y, z), &turf) in &self.world.resource::<map_loader::TurfIndex>().0 {
            let index = ((z - 1) as usize)
                .checked_mul(plane)
                .and_then(|offset| offset.checked_add((y - 1) as usize * width))
                .and_then(|offset| offset.checked_add((x - 1) as usize))
                .filter(|&index| index < capacity)
                .ok_or_else(|| {
                    EcsVmError::Unsupported(format!(
                        "turf ({x},{y},{z}) lies outside world dimensions"
                    ))
                })?;
            if turf_entities[index].is_some() {
                return Err(EcsVmError::Unsupported(format!(
                    "world topology duplicates turf ({x},{y},{z})"
                )));
            }
            let area = self
                .world
                .get::<map_loader::DmLocation>(turf)
                .and_then(|location| location.0)
                .ok_or_else(|| {
                    EcsVmError::Unsupported(format!("turf ({x},{y},{z}) has no containing area"))
                })?;
            turf_entities[index] = Some(turf.to_bits());
            area_entities[index] = Some(area.to_bits());
        }
        let collect_complete = |values: Vec<Option<u64>>, kind: &str| {
            values
                .into_iter()
                .enumerate()
                .map(|(index, value)| {
                    value.ok_or_else(|| {
                        EcsVmError::Unsupported(format!(
                            "world topology is missing {kind} at linear index {index}"
                        ))
                    })
                })
                .collect::<Result<Vec<_>, _>>()
        };
        Ok(WorldMapTopology {
            dimensions,
            turf_entities: collect_complete(turf_entities, "turf")?,
            area_entities: collect_complete(area_entities, "area")?,
        })
    }

    /// Read the canonical scalar appearance inputs used by the initial map
    /// serializer. Overlay/underlay/filter graphs are published separately
    /// because they recursively reference other appearances.
    pub fn atom_appearance_default_type(
        &self,
        entity_bits: u64,
    ) -> Result<Option<u32>, EcsVmError> {
        let entity = Entity::from_bits(entity_bits);
        let type_id = runtime::entity_type(&self.world, entity)?;
        Ok(self
            .runtime
            .fields_are_default(&self.world, entity, &APPEARANCE_FIELDS)
            .then_some(type_id))
    }

    pub fn atom_appearance_snapshot(
        &self,
        entity: Entity,
    ) -> Result<AtomAppearanceSnapshot, EcsVmError> {
        let values = self
            .runtime
            .load_fields(&self.world, entity, &APPEARANCE_FIELDS)?;
        let value = |name: &str| {
            let index = APPEARANCE_FIELDS
                .iter()
                .position(|field| *field == name)
                .unwrap_or(APPEARANCE_FIELDS.len());
            values[index].clone()
        };
        let text = |name: &str| match value(name) {
            DmValue::Null => Ok(String::new()),
            DmValue::String(value) => Ok(value),
            value => Err(EcsVmError::Unsupported(format!(
                "appearance field {name} is not text: {value:?}"
            ))),
        };
        let number = |name: &str| match value(name) {
            DmValue::Number(value) if value.is_finite() => Ok(value),
            value => Err(EcsVmError::Unsupported(format!(
                "appearance field {name} is not a finite number: {value:?}"
            ))),
        };
        let integer = |name: &str, minimum: i64, maximum: i64| {
            let value = number(name)?.trunc() as i64;
            if !(minimum..=maximum).contains(&value) {
                return Err(EcsVmError::Unsupported(format!(
                    "appearance field {name} is outside {minimum}..={maximum}: {value}"
                )));
            }
            Ok(value)
        };
        let icon = match value("icon") {
            DmValue::Null => None,
            DmValue::ResourcePath(path) | DmValue::String(path) => Some(path),
            DmValue::Resource(id) => self
                .runtime
                .resource_path(id)
                .ok_or_else(|| {
                    EcsVmError::Unsupported(format!("appearance icon resource {id} is unresolved"))
                })?
                .into(),
            value => {
                return Err(EcsVmError::Unsupported(format!(
                    "appearance icon is not a resource: {value:?}"
                )));
            }
        };
        let color = match value("color") {
            DmValue::Null => None,
            DmValue::String(value) if value.is_empty() => None,
            DmValue::String(value) => Some(value),
            value => {
                return Err(EcsVmError::Unsupported(format!(
                    "appearance color is not text: {value:?}"
                )));
            }
        };
        Ok(AtomAppearanceSnapshot {
            name: text("name")?,
            description: text("desc")?,
            icon,
            icon_state: text("icon_state")?,
            direction: integer("dir", i32::MIN as i64, i32::MAX as i64)? as i32,
            opacity: number("opacity")? != 0.0,
            density: number("density")? != 0.0,
            luminosity: integer("luminosity", 0, u8::MAX as i64)? as u8,
            layer_bits: number("layer")?.to_bits(),
            plane: integer("plane", i16::MIN as i64, i16::MAX as i64)? as i16,
            invisibility: integer("invisibility", 0, u8::MAX as i64)? as u8,
            pixel_x: integer("pixel_x", i16::MIN as i64, i16::MAX as i64)? as i16,
            pixel_y: integer("pixel_y", i16::MIN as i64, i16::MAX as i64)? as i16,
            pixel_w: integer("pixel_w", i16::MIN as i64, i16::MAX as i64)? as i16,
            pixel_z: integer("pixel_z", i16::MIN as i64, i16::MAX as i64)? as i16,
            alpha: integer("alpha", 0, u8::MAX as i64)? as u8,
            color,
            blend_mode: integer("blend_mode", 0, u8::MAX as i64)? as u8,
            appearance_flags: integer("appearance_flags", 0, u32::MAX as i64)? as u32,
        })
    }

    pub fn atom_appearance_snapshot_bits(
        &self,
        entity_bits: u64,
    ) -> Result<AtomAppearanceSnapshot, EcsVmError> {
        self.atom_appearance_snapshot(Entity::from_bits(entity_bits))
    }

    /// Synchronize DM's `/world` coordinate bounds with the currently
    /// published map set before `/world/New()` observes them.
    pub fn set_world_dimensions(
        &mut self,
        max_x: u32,
        max_y: u32,
        max_z: u32,
    ) -> Result<(), EcsVmError> {
        let Some(world) = self.dm_world else {
            return Ok(());
        };
        let type_id = runtime::entity_type(&self.world, world)?;
        let fields = self.runtime.visible_field_names(type_id);
        for (name, value) in [("maxx", max_x), ("maxy", max_y), ("maxz", max_z)] {
            if fields.iter().any(|field| field == name) {
                self.store_field(world, name, DmValue::Number(value as f64))?;
            }
        }
        Ok(())
    }

    pub fn change_type(&mut self, entity: Entity, to: u32) -> Result<(), EcsVmError> {
        let from = runtime::entity_type(&self.world, entity)?;
        self.runtime
            .transition_entity(&mut self.world, entity, from, to)?;
        self.world
            .get_mut::<DmIdentity>(entity)
            .ok_or(EcsVmError::InvalidEntity(entity))?
            .type_id = to;
        Ok(())
    }

    /// Commit the two DM-visible halves of a client/mob association together.
    pub fn associate_client_mob(&mut self, client: Entity, mob: Entity) -> Result<(), EcsVmError> {
        self.set_client_mob(client, Some(mob))
    }

    fn set_client_mob(&mut self, client: Entity, mob: Option<Entity>) -> Result<(), EcsVmError> {
        runtime::entity_type(&self.world, client)?;
        if let Some(mob) = mob {
            runtime::entity_type(&self.world, mob)?;
        }
        if let Some(previous) = self.world.get::<DmClientMob>(client).copied() {
            self.world.entity_mut(previous.0).remove::<DmMobClient>();
            adjust_world_entity_reference(&self.world, Some(previous.0), None);
            adjust_world_entity_reference(&self.world, Some(client), None);
        }
        self.world.entity_mut(client).remove::<DmClientMob>();
        if let Some(mob) = mob {
            if let Some(previous) = self.world.get::<DmMobClient>(mob).copied() {
                self.world.entity_mut(previous.0).remove::<DmClientMob>();
                adjust_world_entity_reference(&self.world, Some(mob), None);
                adjust_world_entity_reference(&self.world, Some(previous.0), None);
            }
            self.world.entity_mut(client).insert(DmClientMob(mob));
            self.world.entity_mut(mob).insert(DmMobClient(client));
            adjust_world_entity_reference(&self.world, None, Some(mob));
            adjust_world_entity_reference(&self.world, None, Some(client));
        }
        Ok(())
    }

    pub fn load_field(&self, entity: Entity, name: &str) -> Result<DmValue, EcsVmError> {
        if self.dm_world == Some(entity) {
            match name {
                "realtime" => {
                    // BYOND exposes deciseconds elapsed since 2000-01-01 UTC,
                    // not Unix time. `time2text(world.realtime, ...)` depends
                    // on this epoch for UTC calendar fields.
                    const BYOND_EPOCH_UNIX_SECONDS: u64 = 946_684_800;
                    let unix = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap_or_default();
                    let deciseconds = unix
                        .as_secs()
                        .saturating_sub(BYOND_EPOCH_UNIX_SECONDS)
                        .saturating_mul(10)
                        .saturating_add(u64::from(unix.subsec_millis() / 100));
                    return Ok(DmValue::Number(deciseconds as f64));
                }
                "time" => {
                    return Ok(DmValue::Number(
                        self.world.resource::<DmWorldTime>().deciseconds() as f64,
                    ));
                }
                "tick_usage" | "cpu" => {
                    if !self.scheduler_tick_accounting {
                        return Ok(DmValue::Number(0.0));
                    }
                    let elapsed = (self.scheduler_cpu_elapsed
                        + self
                            .scheduler_active_started
                            .map(|started| started.elapsed())
                            .unwrap_or_default())
                    .saturating_sub(self.scheduler_host_maintenance_elapsed);
                    let current =
                        elapsed.as_secs_f64() / self.scheduler_tick_duration.as_secs_f64() * 100.0;
                    return Ok(DmValue::Number(current));
                }
                "view" => {
                    let value = self.runtime.load_field(&self.world, entity, name)?;
                    // The JSON preserves rectangular view declarations as text,
                    // but BYOND exposes a centerable square view as its radius.
                    // For example, `world.view = "15x15"` reads back as 7.
                    if let DmValue::String(view) = &value
                        && let Some((width, height)) = view.split_once(['x', 'X'])
                        && let (Ok(width), Ok(height)) =
                            (width.trim().parse::<u32>(), height.trim().parse::<u32>())
                        && width == height
                        && width % 2 == 1
                    {
                        return Ok(DmValue::Number(((width - 1) / 2) as f64));
                    }
                    return Ok(value);
                }
                _ => {}
            }
        }
        if name == "mob" {
            if let Some(link) = self.world.get::<DmClientMob>(entity) {
                return Ok(DmValue::Entity(link.0));
            }
        }
        if name == "client" {
            if let Some(link) = self.world.get::<DmMobClient>(entity) {
                return Ok(DmValue::Entity(link.0));
            }
        }
        if matches!(name, "x" | "y" | "z") {
            let position = if self.world.get::<map_loader::MapObjectKind>(entity)
                == Some(&map_loader::MapObjectKind::Turf)
            {
                self.world.get::<map_loader::MapPosition>(entity).copied()
            } else {
                self.containing_turf(entity)?
                    .and_then(|turf| self.world.get::<map_loader::MapPosition>(turf).copied())
            };
            return Ok(DmValue::Number(match (name, position) {
                ("x", Some(position)) => position.x as f64,
                ("y", Some(position)) => position.y as f64,
                ("z", Some(position)) => position.z as f64,
                _ => 0.0,
            }));
        }
        if name == "loc"
            && let Some(location) = self.world.get::<map_loader::DmLocation>(entity)
        {
            return Ok(location.0.map(DmValue::Entity).unwrap_or(DmValue::Null));
        }
        if name == "contents"
            && let Some(contents) = self.world.get::<map_loader::DmContents>(entity)
        {
            return Ok(DmValue::List(DmList::new(
                contents.0.iter().copied().map(DmValue::Entity).collect(),
            )));
        }
        let is_client_builtin_list = matches!(name, "screen" | "images")
            && matches!(
                self.runtime.resolve_type_query(&rustydream_native_core::TypeQuery::Path(
                    "/client".into()
                )),
                rustydream_native_core::ResolvedTypeQuery::Type(client_type)
                    if runtime::entity_type(&self.world, entity)
                        .is_ok_and(|type_id| self.runtime.is_subtype(type_id, client_type))
            );
        if matches!(name, "vis_contents" | "vis_locs") || is_client_builtin_list {
            return self.with_object_vars(entity, |vars| DmValue::List(vars.builtin_list(name)));
        }
        if let Some(regex) = self.world.get::<native::NativeRegex>(entity) {
            let state = regex.0.state();
            match name {
                "index" => return Ok(DmValue::Number(state.index as f64)),
                "next" => return Ok(DmValue::Number(state.next_search_position as f64)),
                "text" => {
                    return Ok(state
                        .text
                        .clone()
                        .map(DmValue::String)
                        .unwrap_or(DmValue::Null));
                }
                "group" => {
                    return Ok(DmValue::list(
                        state
                            .groups
                            .iter()
                            .map(|value| {
                                value.clone().map(DmValue::String).unwrap_or(DmValue::Null)
                            })
                            .collect(),
                    ));
                }
                _ => {}
            }
        }
        if let Some(savefile) = self.world.get::<DmSavefile>(entity) {
            let state = savefile
                .state
                .lock()
                .map_err(|_| EcsVmError::Savefile("savefile handle lock poisoned".into()))?;
            match name {
                "cd" => return Ok(DmValue::String(state.current_dir.clone())),
                "eof" => return Ok(DmValue::Number(state.eof as u8 as f64)),
                "name" => return Ok(DmValue::String(state.name.clone())),
                "dir" => {
                    return Ok(DmValue::List(DmList::savefile_dir(savefile.state.clone())));
                }
                _ => {}
            }
        }
        if name == "vars" {
            let type_id = runtime::entity_type(&self.world, entity)?;
            return self.with_object_vars(entity, |vars| {
                DmValue::AssociativeList(vars.list(self.runtime.as_ref(), type_id))
            });
        }
        if name == "verbs" {
            let type_id = runtime::entity_type(&self.world, entity)?;
            return self.with_object_vars(entity, |vars| {
                DmValue::List(vars.verbs(self.runtime.as_ref(), type_id))
            });
        }
        if let Some(appearance) = self.world.get::<DmAppearanceLists>(entity) {
            if matches!(name, "overlays" | "underlays") {
                let slot = if name == "overlays" {
                    &appearance.overlays
                } else {
                    &appearance.underlays
                };
                if let Some(list) = slot.read().as_deref().cloned() {
                    return Ok(DmValue::List(list));
                }
                let dirty_any = self.world.resource::<AppearanceDirtyAny>().0.clone();
                let dirty_queue = self.world.resource::<AppearanceDirtyQueue>().0.clone();
                let mut slot = slot.write();
                let list = slot
                    .get_or_insert_with(|| {
                        Box::new(DmList::appearance(
                            appearance.dirty.clone(),
                            dirty_any,
                            entity,
                            dirty_queue,
                        ))
                    })
                    .as_ref()
                    .clone();
                return Ok(DmValue::List(list));
            }
        }
        let type_id = runtime::entity_type(&self.world, entity)?;
        let resolution = self.resolve_field_inline_cached(type_id, name);
        let result = match resolution {
            CachedFieldResolution::Semantic(field) => {
                self.runtime
                    .load_semantic_field(&self.world, entity, field, name)
            }
            CachedFieldResolution::StaticGlobal(slot) => return self.load_global(slot),
            CachedFieldResolution::Generated(Some(token)) => {
                self.runtime.load_field_token(&self.world, entity, token)
            }
            CachedFieldResolution::Generated(None) | CachedFieldResolution::RuntimeFallback => {
                self.runtime.load_field(&self.world, entity, name)
            }
        };
        let result = match result {
            Err(EcsVmError::UnknownField(_)) => match self.runtime.type_global_id(type_id, name) {
                Some(slot) => self.load_global(slot),
                None => Err(EcsVmError::UnknownField(name.into())),
            },
            result => result,
        };
        result.map_err(|error| match error {
            EcsVmError::UnknownField(_) => EcsVmError::UnknownField(format!(
                "{name} on {} (type {type_id}, entity {entity:?})",
                self.runtime
                    .type_path(type_id)
                    .unwrap_or_else(|| "<unknown type>".into())
            )),
            error => error,
        })
    }

    /// Read a field through a DM expression. BYOND invalidates references to a
    /// datum when it is deleted, so an entity handle already captured in an
    /// executing frame behaves as null rather than as a dangling ECS handle.
    /// The public host API remains strict so diagnostics still catch misuse.
    fn dereference_field(&self, entity: Entity, name: &str) -> Result<DmValue, EcsVmError> {
        if self.world.get::<DmIdentity>(entity).is_none() {
            Ok(DmValue::Null)
        } else {
            self.load_field(entity, name)
        }
    }

    /// Read a field in executable DM code, materializing host-backed builtin
    /// values which OpenDream does not store directly in the JSON field slot.
    fn dereference_expression_field(
        &mut self,
        entity: Entity,
        name: &str,
    ) -> Result<DmValue, EcsVmError> {
        let value = self.dereference_field(entity, name)?;
        if name != "transform" || value != DmValue::Null {
            return Ok(value);
        }
        let type_id = runtime::entity_type(&self.world, entity)?;
        if !self
            .atom_type
            .is_some_and(|atom_type| self.runtime.is_subtype(type_id, atom_type))
        {
            return Ok(value);
        }
        let rustydream_native_core::ResolvedTypeQuery::Type(matrix_type) = self
            .runtime
            .resolve_type_query(&rustydream_native_core::TypeQuery::Path("/matrix".into()))
        else {
            return Ok(value);
        };
        let matrix = self.allocate(matrix_type)?;
        self.world
            .entity_mut(matrix)
            .insert(NativeMatrix::default());
        Ok(DmValue::Entity(matrix))
    }

    pub fn load_global(&self, id: u32) -> Result<DmValue, EcsVmError> {
        self.world
            .resource::<DmGlobals>()
            .0
            .get(id as usize)
            .cloned()
            .ok_or(EcsVmError::InvalidGlobal(id))
    }

    fn refresh_native_global_mirror(&mut self) {
        let revision = self.global_revision.load(Ordering::Acquire);
        if revision == self.native_global_revision {
            return;
        }
        let values = self.world.resource::<DmGlobals>().0.0.read().clone();
        self.native_global_payloads.resize(values.len(), 0.0);
        self.native_global_tags.resize(values.len(), 0);
        for (index, value) in values.iter().enumerate() {
            let (payload, tag) =
                rustydream_jit::encode_native_value(self.full_native_transport_value(value));
            self.native_global_payloads[index] = payload;
            self.native_global_tags[index] = tag;
        }
        self.native_global_revision = revision;
    }

    fn native_global_parts(&mut self, id: u32) -> Result<(f64, u8), EcsVmError> {
        self.refresh_native_global_mirror();
        self.native_global_payloads
            .get(id as usize)
            .copied()
            .zip(self.native_global_tags.get(id as usize).copied())
            .ok_or(EcsVmError::InvalidGlobal(id))
    }

    pub fn store_global(&mut self, id: u32, value: DmValue) -> Result<(), EcsVmError> {
        self.refresh_native_global_mirror();
        let previous = self.load_global(id)?;
        *self
            .world
            .resource::<DmGlobals>()
            .0
            .get_mut(id as usize)
            .ok_or(EcsVmError::InvalidGlobal(id))? = value;
        let replacement = self.load_global(id)?;
        self.adjust_persistent_reference(Some(&previous), Some(&replacement));
        let (payload, tag) =
            rustydream_jit::encode_native_value(self.full_native_transport_value(&replacement));
        self.native_global_payloads[id as usize] = payload;
        self.native_global_tags[id as usize] = tag;
        self.native_global_revision = self
            .global_revision
            .fetch_add(1, Ordering::AcqRel)
            .saturating_add(1);
        Ok(())
    }

    pub fn store_field(
        &mut self,
        entity: Entity,
        name: &str,
        value: DmValue,
    ) -> Result<(), EcsVmError> {
        let engine_managed = (name == "loc"
            && self.world.get::<map_loader::DmLocation>(entity).is_some())
            || (name == "mob" && {
                let type_id = runtime::entity_type(&self.world, entity)?;
                matches!(
                    self.runtime.resolve_type_query(
                        &rustydream_native_core::TypeQuery::Path("/client".into())
                    ),
                    rustydream_native_core::ResolvedTypeQuery::Type(client_type)
                        if self.runtime.is_subtype(type_id, client_type)
                )
            });
        if engine_managed {
            return self.store_field_untracked(entity, name, value);
        }
        let previous = self.load_field(entity, name).ok();
        self.store_field_untracked(entity, name, value)?;
        let replacement = self.load_field(entity, name).ok();
        self.adjust_persistent_reference(previous.as_ref(), replacement.as_ref());
        Ok(())
    }

    fn adjust_persistent_reference(
        &mut self,
        previous: Option<&DmValue>,
        replacement: Option<&DmValue>,
    ) {
        let counts = self.world.resource::<DmReferenceCounts>().0.clone();
        adjust_persistent_value_roots(&counts, previous, replacement);
    }

    /// References currently installed directly in persistent DM fields. This
    /// is one constituent of BYOND `refcount()`; list ownership, globals,
    /// spatial links, and execution-frame roots are added by their own stores.
    pub fn persistent_field_reference_count(&self, entity: Entity) -> u64 {
        self.world
            .resource::<DmReferenceCounts>()
            .0
            .lock()
            .expect("DM reference count lock poisoned")
            .direct_entities
            .get(&entity)
            .copied()
            .unwrap_or(0)
    }

    /// Count semantic DM references without walking every ECS entity. Fields
    /// and globals are maintained at mutation time; only the comparatively
    /// small execution stacks and the contents of live lists are traversed at
    /// the query boundary. MIR SSA slots are deliberately omitted because
    /// they are implementation copies, not DM-visible storage locations.
    fn reference_count(&mut self, target: &DmValue, active_frames: &[ExecutionFrame]) -> u64 {
        let maintenance_started = Instant::now();
        enum Target {
            Entity(Entity),
            List(u64),
        }

        let target = match target {
            DmValue::Entity(entity) => Target::Entity(*entity),
            DmValue::List(list) | DmValue::AssociativeList(list) => Target::List(list.identity()),
            _ => return 0,
        };

        let counts = self.world.resource::<DmReferenceCounts>().0.clone();
        refresh_list_reference_graph(&counts);
        let mut state = counts.lock().expect("DM reference count lock poisoned");
        let mut count = match target {
            Target::Entity(entity) => {
                state.direct_entities.get(&entity).copied().unwrap_or(0)
                    + state
                        .list_entity_references
                        .get(&entity)
                        .copied()
                        .unwrap_or(0)
            }
            Target::List(identity) => {
                state
                    .lists
                    .get(&identity)
                    .map(|(_, roots)| *roots)
                    .unwrap_or(0)
                    + state.list_references.get(&identity).copied().unwrap_or(0)
            }
        };

        let mut pending_lists = Vec::new();

        fn scan_value(
            value: &DmValue,
            target: &Target,
            count: &mut u64,
            pending_lists: &mut Vec<DmList>,
        ) {
            match value {
                DmValue::Entity(entity) => {
                    if matches!(target, Target::Entity(candidate) if candidate == entity) {
                        *count += 1;
                    }
                }
                DmValue::List(list) | DmValue::AssociativeList(list) => {
                    if matches!(target, Target::List(identity) if *identity == list.identity()) {
                        *count += 1;
                    }
                    if list.globals.is_none()
                        && list.object.is_none()
                        && list.savefile_dir.is_none()
                    {
                        pending_lists.push(list.clone());
                    }
                }
                DmValue::Tuple(values) => {
                    for value in values {
                        scan_value(value, target, count, pending_lists);
                    }
                }
                _ => {}
            }
        }

        let mut scan_frame = |frame: &ExecutionFrame| {
            for value in frame.arguments.iter().chain(&frame.locals) {
                scan_value(value, &target, &mut count, &mut pending_lists);
            }
            for activation in &frame.ordinary_native_stack {
                for value in activation
                    .arguments
                    .iter()
                    .chain(&activation.locals)
                    .chain(activation.spills.0.iter().flatten())
                {
                    scan_value(value, &target, &mut count, &mut pending_lists);
                }
            }
            for entity in [frame.source, frame.usr].into_iter().flatten() {
                if matches!(target, Target::Entity(candidate) if candidate == entity) {
                    count += 1;
                }
            }
        };
        let mut pending_frames = active_frames.iter().collect::<Vec<_>>();
        while let Some(frame) = pending_frames.pop() {
            scan_frame(frame);
            pending_frames.extend(&frame.full_native_inline_frames);
        }
        // Suspended native continuations can be large. Borrow their canonical
        // frames in place: cloning every stack for every refcount() call made
        // CHOMP's GC HandleQueue take roughly one world tick per entry, long
        // enough for the healthy master controller to trip its failsafe.
        let mut query = self.world.query::<&SuspendedFrames>();
        for suspended in query.iter(&self.world) {
            let mut pending_frames = suspended.0.iter().collect::<Vec<_>>();
            while let Some(frame) = pending_frames.pop() {
                scan_frame(frame);
                pending_frames.extend(&frame.full_native_inline_frames);
            }
        }

        let mut visited_lists = BTreeSet::new();
        let mut transient_snapshots = std::mem::take(&mut state.transient_list_snapshots);
        let mut next_transient_snapshots = BTreeMap::new();
        while let Some(list) = pending_lists.pop() {
            let identity = list.identity();
            if state.reachable_lists.contains(&identity) || !visited_lists.insert(identity) {
                continue;
            }
            let needs_refresh = transient_snapshots
                .get(&identity)
                .is_none_or(|snapshot| snapshot.revision != list.revision());
            if needs_refresh {
                transient_snapshots.insert(identity, snapshot_list_references(&list));
            }
            let snapshot = &transient_snapshots[&identity];
            count += match &target {
                Target::Entity(entity) => {
                    snapshot.entity_references.get(entity).copied().unwrap_or(0)
                }
                Target::List(identity) => {
                    snapshot.list_references.get(identity).copied().unwrap_or(0)
                }
            };
            pending_lists.extend(snapshot.children.iter().cloned());
            next_transient_snapshots.insert(identity, snapshot.clone());
        }
        state.transient_list_snapshots = next_transient_snapshots;
        drop(state);
        self.scheduler_host_maintenance_elapsed += maintenance_started.elapsed();
        count
    }

    fn store_field_untracked(
        &mut self,
        entity: Entity,
        name: &str,
        value: DmValue,
    ) -> Result<(), EcsVmError> {
        if name == "mob" {
            let type_id = runtime::entity_type(&self.world, entity)?;
            let is_client = matches!(
                self.runtime.resolve_type_query(&rustydream_native_core::TypeQuery::Path(
                    "/client".into()
                )),
                rustydream_native_core::ResolvedTypeQuery::Type(client_type)
                    if self.runtime.is_subtype(type_id, client_type)
            );
            if is_client {
                let mob = match value {
                    DmValue::Null => None,
                    DmValue::Entity(mob) => Some(mob),
                    _ => return Err(EcsVmError::ExpectedEntity),
                };
                return self.set_client_mob(entity, mob);
            }
        }
        if name == "loc" && self.world.get::<map_loader::DmLocation>(entity).is_some() {
            let destination = match value {
                DmValue::Null => None,
                DmValue::Entity(destination) => Some(destination),
                _ => return Err(EcsVmError::ExpectedEntity),
            };
            return map_loader::set_location(&mut self.world, entity, destination)
                .map_err(|error| EcsVmError::Unsupported(error.to_string()));
        }
        let is_client_builtin_list = matches!(name, "screen" | "images")
            && matches!(
                self.runtime.resolve_type_query(&rustydream_native_core::TypeQuery::Path(
                    "/client".into()
                )),
                rustydream_native_core::ResolvedTypeQuery::Type(client_type)
                    if runtime::entity_type(&self.world, entity)
                        .is_ok_and(|type_id| self.runtime.is_subtype(type_id, client_type))
            );
        if matches!(name, "vis_contents" | "vis_locs") || is_client_builtin_list {
            let list = self.with_object_vars(entity, |vars| vars.builtin_list(name))?;
            list.cut(1, 0);
            if !matches!(value, DmValue::Null) {
                list.combine(&value)?;
            }
            return Ok(());
        }
        if let Some(savefile) = self.world.get::<DmSavefile>(entity).cloned() {
            match name {
                "cd" => {
                    let DmValue::String(directory) = value else {
                        return Err(EcsVmError::Savefile(format!(
                            "cannot change savefile directory to {value:?}"
                        )));
                    };
                    return with_savefile_state(&savefile.state, |backing, state| {
                        backing.set_current_dir(&directory)?;
                        state.current_dir = backing.current_dir();
                        state.eof = false;
                        Ok(())
                    });
                }
                "eof" => {
                    let value = match value {
                        DmValue::Number(value) if value.is_finite() => value as i32,
                        _ => 0,
                    };
                    return with_savefile_state(&savefile.state, |backing, state| {
                        backing.set_eof(value);
                        state.eof = backing.eof();
                        Ok(())
                    });
                }
                "name" | "dir" => {
                    return Err(EcsVmError::Savefile(format!(
                        "cannot set read-only savefile field `{name}`"
                    )));
                }
                _ => {}
            }
        }
        if matches!(name, "overlays" | "underlays")
            && self.world.get::<DmAppearanceLists>(entity).is_some()
        {
            let dirty_any = self.world.resource::<AppearanceDirtyAny>().0.clone();
            let dirty_queue = self.world.resource::<AppearanceDirtyQueue>().0.clone();
            let appearance = self.world.get_mut::<DmAppearanceLists>(entity).unwrap();
            let replacement = match value {
                DmValue::List(list) | DmValue::AssociativeList(list) => list.with_dirty(
                    appearance.dirty.clone(),
                    dirty_any.clone(),
                    entity,
                    dirty_queue.clone(),
                ),
                DmValue::Null => DmList::appearance(
                    appearance.dirty.clone(),
                    dirty_any.clone(),
                    entity,
                    dirty_queue.clone(),
                ),
                value => DmList::new(vec![value]).with_dirty(
                    appearance.dirty.clone(),
                    dirty_any.clone(),
                    entity,
                    dirty_queue.clone(),
                ),
            };
            let slot = if name == "overlays" {
                &appearance.overlays
            } else {
                &appearance.underlays
            };
            *slot.write() = Some(Box::new(replacement));
            drop(appearance);
            self.runtime.mark_appearance_dirty(&mut self.world, entity);
            return Ok(());
        }
        let type_id = runtime::entity_type(&self.world, entity)?;
        let resolution = self.resolve_field_inline_cached(type_id, name);
        let result = match resolution {
            CachedFieldResolution::Semantic(field) => self.runtime.store_semantic_field(
                &mut self.world,
                entity,
                field,
                name,
                value.clone(),
            ),
            CachedFieldResolution::StaticGlobal(slot) => return self.store_global(slot, value),
            CachedFieldResolution::Generated(Some(token)) => {
                self.runtime
                    .store_field_token(&mut self.world, entity, token, value.clone())
            }
            CachedFieldResolution::Generated(None) | CachedFieldResolution::RuntimeFallback => self
                .runtime
                .store_field(&mut self.world, entity, name, value.clone()),
        };
        match result {
            Err(EcsVmError::UnknownField(_)) => match self.runtime.type_global_id(type_id, name) {
                Some(slot) => self.store_global(slot, value),
                None => Err(EcsVmError::UnknownField(name.into())),
            },
            result => result,
        }
    }

    fn dm_to_save_value(&self, value: &DmValue) -> Result<SaveValue, EcsVmError> {
        fn convert(
            vm: &EcsVm,
            value: &DmValue,
            active_lists: &mut BTreeSet<u64>,
            depth: usize,
        ) -> Result<SaveValue, EcsVmError> {
            if depth > SavefileLimits::default().max_depth {
                return Err(EcsVmError::Savefile(
                    "savefile value exceeds maximum nesting depth".into(),
                ));
            }
            Ok(match value {
                DmValue::Null => SaveValue::Null,
                DmValue::Number(value) => SaveValue::number(*value as f32),
                DmValue::String(value) => SaveValue::Text(value.clone()),
                DmValue::TypePath(path) => SaveValue::TypePath(path.clone()),
                DmValue::Type(type_id) => {
                    SaveValue::TypePath(vm.runtime.type_path(*type_id).ok_or_else(|| {
                        EcsVmError::Savefile(format!(
                            "cannot serialize unknown DM type id {type_id}"
                        ))
                    })?)
                }
                DmValue::ResourcePath(path) => SaveValue::ResourcePath(path.clone()),
                DmValue::Tuple(values) => SaveValue::List(
                    values
                        .iter()
                        .map(|value| convert(vm, value, active_lists, depth + 1))
                        .collect::<Result<_, _>>()?,
                ),
                DmValue::List(list) | DmValue::AssociativeList(list) => {
                    let identity = list.identity();
                    if !active_lists.insert(identity) {
                        return Err(EcsVmError::Savefile(
                            "cyclic DM lists require graph-aware object serialization".into(),
                        ));
                    }
                    let data = list.data.read().clone();
                    let converted = if matches!(value, DmValue::AssociativeList(_))
                        || !data.associations.is_empty()
                    {
                        if data.values.len() != data.associations.len()
                            || data.values.iter().any(|key| {
                                !data
                                    .associations
                                    .iter()
                                    .any(|(candidate, _)| candidate == key)
                            })
                        {
                            return Err(EcsVmError::Savefile(
                                "mixed sequential/associative DM lists are not representable by the current savefile codec"
                                    .into(),
                            ));
                        }
                        let mut entries = Vec::with_capacity(data.values.len());
                        for key in &data.values {
                            let associated = data
                                .associations
                                .iter()
                                .find(|(candidate, _)| candidate == key)
                                .expect("association coverage checked")
                                .1
                                .clone();
                            // The pair is emitted even when `associated` is DM
                            // null; this is how an assoc-null entry remains
                            // distinguishable from a sequential list value.
                            entries.push((
                                convert(vm, key, active_lists, depth + 1)?,
                                convert(vm, &associated, active_lists, depth + 1)?,
                            ));
                        }
                        SaveValue::Assoc(entries)
                    } else {
                        SaveValue::List(
                            data.values
                                .iter()
                                .map(|value| convert(vm, value, active_lists, depth + 1))
                                .collect::<Result<_, _>>()?,
                        )
                    };
                    active_lists.remove(&identity);
                    converted
                }
                DmValue::Entity(entity) => {
                    if let Some(native::NativeStartupObject(
                        rustydream_native_core::StartupObject::Icon(icon),
                    )) = vm.world.get::<native::NativeStartupObject>(*entity)
                    {
                        return Ok(match &icon.source {
                            rustydream_native_core::NativeValue::Null => SaveValue::Null,
                            rustydream_native_core::NativeValue::ResourcePath(path) => {
                                SaveValue::ResourcePath(path.clone())
                            }
                            rustydream_native_core::NativeValue::Resource(id) => {
                                SaveValue::ResourcePath(vm.runtime.resource_path(*id).ok_or_else(
                                    || {
                                        EcsVmError::Savefile(format!(
                                            "icon source resource {id} has no logical path"
                                        ))
                                    },
                                )?)
                            }
                            source => {
                                return Err(EcsVmError::Savefile(format!(
                                    "native icon source {source:?} requires pixel snapshot serialization"
                                )));
                            }
                        });
                    }
                    let type_path = runtime::entity_type(&vm.world, *entity)
                        .ok()
                        .and_then(|type_id| vm.runtime.type_path(type_id))
                        .unwrap_or_else(|| "<unknown>".into());
                    if type_path == "/icon" || type_path.starts_with("/icon/") {
                        let bits = entity.to_bits();
                        return Ok(SaveValue::ObjectReference(SavedObjectReference {
                            slot: bits & u32::MAX as u64,
                            generation: (bits >> 32) as u32,
                        }));
                    }
                    return Err(EcsVmError::Savefile(format!(
                        "saving object {entity:?} ({type_path}) requires a resumable Write(savefile) callback and graph snapshot continuation"
                    )));
                }
                DmValue::Resource(id) => {
                    return Err(EcsVmError::Savefile(format!(
                        "resource id {id} has no logical path or embedded bytes"
                    )));
                }
                DmValue::Procedure(_) | DmValue::OutputTarget(_) | DmValue::Raw(_) => {
                    return Err(EcsVmError::Savefile(format!(
                        "DM value {value:?} cannot be serialized"
                    )));
                }
            })
        }
        convert(self, value, &mut BTreeSet::new(), 0)
    }

    fn save_value_to_dm(&self, value: SaveValue, depth: usize) -> Result<DmValue, EcsVmError> {
        if depth > SavefileLimits::default().max_depth {
            return Err(EcsVmError::Savefile(
                "loaded savefile value exceeds maximum nesting depth".into(),
            ));
        }
        Ok(match value {
            SaveValue::Null => DmValue::Null,
            SaveValue::Bool(value) => DmValue::Number(value as u8 as f64),
            SaveValue::NumberBits(bits) => DmValue::Number(f32::from_bits(bits) as f64),
            SaveValue::Text(value) => DmValue::String(value),
            SaveValue::TypePath(value) => DmValue::TypePath(value),
            SaveValue::ResourcePath(value) => DmValue::ResourcePath(value),
            SaveValue::List(values) => DmValue::list(
                values
                    .into_iter()
                    .map(|value| self.save_value_to_dm(value, depth + 1))
                    .collect::<Result<_, _>>()?,
            ),
            SaveValue::Assoc(values) => DmValue::associative_list(
                values
                    .into_iter()
                    .map(|(key, value)| {
                        Ok((
                            self.save_value_to_dm(key, depth + 1)?,
                            self.save_value_to_dm(value, depth + 1)?,
                        ))
                    })
                    .collect::<Result<_, EcsVmError>>()?,
            ),
            SaveValue::ObjectReference(SavedObjectReference { slot, generation }) => {
                let bits = slot | ((generation as u64) << 32);
                let entity = Entity::try_from_bits(bits)
                    .ok_or_else(|| EcsVmError::Savefile("invalid saved object token".into()))?;
                self.world
                    .get::<DmIdentity>(entity)
                    .ok_or(EcsVmError::InvalidEntity(entity))?;
                DmValue::Entity(entity)
            }
        })
    }

    fn savefile_read_index(&self, entity: Entity, key: &DmValue) -> Result<DmValue, EcsVmError> {
        let DmValue::String(key) = key else {
            return Err(EcsVmError::Savefile(format!(
                "invalid savefile index {key:?}; index must be text"
            )));
        };
        let handle = self
            .world
            .get::<DmSavefile>(entity)
            .cloned()
            .ok_or(EcsVmError::ExpectedList)?;
        let value = with_savefile_state(&handle.state, |savefile, _| savefile.read_dm_index(key))?;
        value
            .map(|value| self.save_value_to_dm(value, 0))
            .transpose()
            .map(|value| value.unwrap_or(DmValue::Null))
    }

    fn savefile_write_index(
        &self,
        entity: Entity,
        key: &DmValue,
        value: &DmValue,
    ) -> Result<(), EcsVmError> {
        let DmValue::String(key) = key else {
            return Err(EcsVmError::Savefile(format!(
                "invalid savefile index {key:?}; index must be text"
            )));
        };
        let handle = self
            .world
            .get::<DmSavefile>(entity)
            .cloned()
            .ok_or(EcsVmError::ExpectedList)?;
        let value = self.dm_to_save_value(value)?;
        with_savefile_state(&handle.state, |savefile, _| {
            if key == "." {
                savefile.write_current(value)
            } else {
                savefile.write(key, value)
            }
        })
    }

    fn savefile_output_current(&self, entity: Entity, value: &DmValue) -> Result<(), EcsVmError> {
        let handle = self
            .world
            .get::<DmSavefile>(entity)
            .cloned()
            .ok_or(EcsVmError::ExpectedEntity)?;
        let value = self.dm_to_save_value(value)?;
        with_savefile_state(&handle.state, |savefile, _| savefile.write_current(value))
    }

    fn savefile_input_current(&self, entity: Entity) -> Result<DmValue, EcsVmError> {
        let handle = self
            .world
            .get::<DmSavefile>(entity)
            .cloned()
            .ok_or(EcsVmError::ExpectedEntity)?;
        let value = with_savefile_state(&handle.state, |savefile, state| {
            let value = savefile.input_current();
            state.eof = true;
            Ok(value)
        })?;
        value
            .map(|value| self.save_value_to_dm(value, 0))
            .transpose()
            .map(|value| value.unwrap_or(DmValue::Null))
    }

    fn flush_savefile(&self, entity: Entity) -> Result<(), EcsVmError> {
        let handle = self
            .world
            .get::<DmSavefile>(entity)
            .cloned()
            .ok_or(EcsVmError::ExpectedEntity)?;
        let backing = handle
            .state
            .lock()
            .map_err(|_| EcsVmError::Savefile("savefile handle lock poisoned".into()))?
            .backing
            .clone();
        backing
            .lock()
            .map_err(|_| EcsVmError::Savefile("savefile backing lock poisoned".into()))?
            .flush()
            .map_err(savefile_error)
    }

    /// Flush every distinct named backing once. Server shutdown calls this
    /// explicitly; tick integration may call it after scheduler work.
    pub fn flush_savefiles(&mut self) -> Result<(), EcsVmError> {
        let mut seen = BTreeSet::new();
        for handle in self.world.query::<&DmSavefile>().iter(&self.world) {
            let backing = handle
                .state
                .lock()
                .map_err(|_| EcsVmError::Savefile("savefile handle lock poisoned".into()))?
                .backing
                .clone();
            let identity = Arc::as_ptr(&backing) as usize;
            if seen.insert(identity) {
                backing
                    .lock()
                    .map_err(|_| EcsVmError::Savefile("savefile backing lock poisoned".into()))?
                    .flush()
                    .map_err(savefile_error)?;
            }
        }
        Ok(())
    }

    fn list_get(&self, collection: &DmValue, key: &DmValue) -> Result<DmValue, EcsVmError> {
        if let DmValue::Entity(entity) = collection {
            if self.world.get::<DmSavefile>(*entity).is_some() {
                return self.savefile_read_index(*entity, key);
            }
        }
        let list = list_reference(collection)?;
        if let Some(entity) = list.object_entity() {
            let DmValue::String(name) = key else {
                return Ok(DmValue::Null);
            };
            return self.load_field(entity, name);
        }
        Ok(list.get(key))
    }
    pub fn load_index(&self, collection: &DmValue, key: &DmValue) -> Result<DmValue, EcsVmError> {
        self.list_get(collection, key)
    }

    /// DM permits membership tests against atoms as shorthand for testing
    /// their `contents` list, in addition to ordinary list membership.
    fn value_is_in(&self, needle: &DmValue, collection: &DmValue) -> Result<bool, EcsVmError> {
        match collection {
            DmValue::Null => Ok(false),
            DmValue::List(list) | DmValue::AssociativeList(list) => Ok(list.contains(needle)),
            DmValue::Entity(entity) => match self.load_field(*entity, "contents") {
                Ok(DmValue::Null) | Err(EcsVmError::UnknownField(_)) => Ok(false),
                Ok(DmValue::List(list)) | Ok(DmValue::AssociativeList(list)) => {
                    Ok(list.contains(needle))
                }
                Ok(value) => Err(EcsVmError::Unsupported(format!(
                    "entity contents is not a list: {value:?}"
                ))),
                Err(error) => Err(error),
            },
            value => Err(EcsVmError::Unsupported(format!(
                "IsInList collection {value:?}"
            ))),
        }
    }

    fn list_set(
        &mut self,
        collection: &DmValue,
        key: DmValue,
        value: DmValue,
    ) -> Result<(), EcsVmError> {
        if let DmValue::Entity(entity) = collection {
            if self.world.get::<DmSavefile>(*entity).is_some() {
                return self.savefile_write_index(*entity, &key, &value);
            }
        }
        let list = list_reference(collection)?;
        if let Some(entity) = list.object_entity() {
            let DmValue::String(name) = key else {
                return Err(EcsVmError::UnknownField(dm_string(&key)));
            };
            return self.store_field(entity, &name, value);
        }
        list.set(key, value)
    }
    pub fn store_index(
        &mut self,
        collection: &DmValue,
        key: DmValue,
        value: DmValue,
    ) -> Result<(), EcsVmError> {
        self.list_set(collection, key, value)
    }

    pub fn copy_list(&self, collection: &DmValue) -> Result<DmValue, EcsVmError> {
        let list = list_reference(collection)?;
        if let Some(entity) = list.object_entity() {
            let entries = list
                .values()
                .into_iter()
                .filter_map(|key| {
                    let DmValue::String(name) = &key else {
                        return None;
                    };
                    self.load_field(entity, name).ok().map(|value| (key, value))
                })
                .collect();
            return Ok(DmValue::associative_list(entries));
        }
        Ok(match collection {
            DmValue::AssociativeList(_) => DmValue::AssociativeList(list.shallow_copy()),
            _ => DmValue::List(list.shallow_copy()),
        })
    }

    pub fn invoke(
        &mut self,
        procedure: u32,
        arguments: Vec<DmValue>,
    ) -> Result<DmValue, EcsVmError> {
        let mut fuel = self.instruction_budget;
        self.executed_instructions = 0;
        self.reset_execution_profile();
        self.active_deadline = self
            .execution_timeout
            .map(|timeout| Instant::now() + timeout);
        let result = self.execute(procedure, arguments, None, &mut fuel);
        self.flush_appearance_dirty();
        self.reclaim_native_handles(true);
        self.active_deadline = None;
        result
    }

    pub fn invoke_with_source(
        &mut self,
        procedure: u32,
        source: Entity,
        arguments: Vec<DmValue>,
    ) -> Result<DmValue, EcsVmError> {
        runtime::entity_type(&self.world, source)?;
        let mut fuel = self.instruction_budget;
        self.executed_instructions = 0;
        self.reset_execution_profile();
        self.active_deadline = self
            .execution_timeout
            .map(|timeout| Instant::now() + timeout);
        let result = self.execute(procedure, arguments, Some(source), &mut fuel);
        self.flush_appearance_dirty();
        self.reclaim_native_handles(true);
        self.active_deadline = None;
        result
    }

    pub fn spawn(&mut self, procedure: u32) -> Result<Entity, EcsVmError> {
        self.spawn_with_context(procedure, Vec::new(), None)
    }

    /// Spawn a resumable call with its complete DM invocation context.
    pub fn spawn_with_context(
        &mut self,
        procedure: u32,
        arguments: Vec<DmValue>,
        source: Option<Entity>,
    ) -> Result<Entity, EcsVmError> {
        self.spawn_with_execution_context(procedure, arguments, source, source)
    }

    fn spawn_with_execution_context(
        &mut self,
        procedure: u32,
        arguments: Vec<DmValue>,
        source: Option<Entity>,
        usr: Option<Entity>,
    ) -> Result<Entity, EcsVmError> {
        self.procedure(procedure)?;
        if let Some(source) = source {
            runtime::entity_type(&self.world, source)?;
        }
        let entity = self
            .world
            .spawn((
                MirFiber {
                    procedure,
                    state: FiberState::Ready,
                },
                FiberExecution {
                    arguments,
                    source,
                    usr,
                    block: self.procedure(procedure)?.entry,
                    incoming: Vec::new(),
                    stop_before: None,
                    wake_tick: self.world.resource::<DmClock>().0,
                },
            ))
            .id();
        self.ready_fibers.push_back(entity);
        Ok(entity)
    }

    /// Spawn pooled world-thread work. Unlike user-visible fibers, the entity
    /// is retained after completion and may be reset with
    /// [`Self::reset_reusable_fiber`].
    pub fn spawn_reusable_with_context(
        &mut self,
        procedure: u32,
        arguments: Vec<DmValue>,
        source: Option<Entity>,
    ) -> Result<Entity, EcsVmError> {
        self.spawn_reusable_with_execution_context(procedure, arguments, source, source)
    }

    pub fn spawn_reusable_with_execution_context(
        &mut self,
        procedure: u32,
        arguments: Vec<DmValue>,
        source: Option<Entity>,
        usr: Option<Entity>,
    ) -> Result<Entity, EcsVmError> {
        self.procedure(procedure)?;
        if let Some(source) = source {
            runtime::entity_type(&self.world, source)?;
        }
        let entity = self
            .world
            .spawn((
                MirFiber {
                    procedure,
                    state: FiberState::Ready,
                },
                FiberExecution {
                    arguments,
                    source,
                    usr,
                    block: self.procedure(procedure)?.entry,
                    incoming: Vec::new(),
                    stop_before: None,
                    wake_tick: self.world.resource::<DmClock>().0,
                },
                ReusableFiber,
            ))
            .id();
        // Reusable fibers are host-scheduled world-thread work (constructors,
        // client lifecycle, verbs). They must begin before background DM
        // fibers can observe the host-published state that caused the work.
        self.ready_fibers.push_front(entity);
        Ok(entity)
    }

    pub fn reset_reusable_fiber(
        &mut self,
        entity: Entity,
        procedure: u32,
        arguments: Vec<DmValue>,
        source: Option<Entity>,
    ) -> Result<(), EcsVmError> {
        self.reset_reusable_fiber_with_execution_context(
            entity, procedure, arguments, source, source,
        )
    }

    pub fn reset_reusable_fiber_with_execution_context(
        &mut self,
        entity: Entity,
        procedure: u32,
        arguments: Vec<DmValue>,
        source: Option<Entity>,
        usr: Option<Entity>,
    ) -> Result<(), EcsVmError> {
        self.procedure(procedure)?;
        if let Some(source) = source {
            runtime::entity_type(&self.world, source)?;
        }
        if self.world.get::<ReusableFiber>(entity).is_none()
            || !self.world.get::<MirFiber>(entity).is_some_and(|fiber| {
                matches!(fiber.state, FiberState::Complete(_) | FiberState::Failed(_))
            })
        {
            return Err(EcsVmError::InvalidEntity(entity));
        }
        let block = self.procedure(procedure)?.entry;
        let wake_tick = self.world.resource::<DmClock>().0;
        let mut entity_mut = self.world.entity_mut(entity);
        entity_mut.insert((
            MirFiber {
                procedure,
                state: FiberState::Ready,
            },
            FiberExecution {
                arguments,
                source,
                usr,
                block,
                incoming: Vec::new(),
                stop_before: None,
                wake_tick,
            },
        ));
        entity_mut.remove::<SuspendedFrames>();
        // Preserve the priority contract of pooled world-thread work when a
        // completed reusable fiber is reset for its next invocation.
        self.ready_fibers.push_front(entity);
        Ok(())
    }

    /// Run one fairness pass and advance one DM tick. This is retained for
    /// explicit step-by-step tooling and tests.
    pub fn run_ready(&mut self) {
        self.scheduler_active_started = Some(Instant::now());
        let now = self.world.resource::<DmClock>().0;
        self.promote_runnable_reusable(now);
        self.run_ready_pass_until(None);
        self.finish_scheduler_tick(now);
    }

    /// Drain fibers runnable at the current DM tick for a bounded wall-clock
    /// slice. A scheduler-quantum yield is only a fairness boundary: it must
    /// not advance `world.time` or delay the fiber until the next host tick.
    /// DM time advances only once all current work has completed, slept, or
    /// waited for input. Exhausting the bounded host CPU slice returns to the
    /// host without changing the logical clock; accumulated `tick_usage`
    /// remains visible so cooperative DM tick checks can sleep on re-entry.
    pub fn run_scheduler_slice(&mut self) {
        self.scheduler_active_started = Some(Instant::now());
        let now = self.world.resource::<DmClock>().0;
        self.promote_runnable_reusable(now);
        let deadline = Instant::now() + self.scheduler_wall_slice;
        loop {
            if !self.run_ready_pass_until(Some(deadline)) {
                self.finish_scheduler_slice(now);
                return;
            }
            if !self.has_runnable_fiber(now) {
                self.finish_scheduler_tick(now);
                return;
            }
            if Instant::now() >= deadline {
                self.finish_scheduler_slice(now);
                return;
            }
        }
    }

    fn promote_runnable_reusable(&mut self, now: u64) {
        let Some(position) = self.ready_fibers.iter().position(|entity| {
            self.world.get::<ReusableFiber>(*entity).is_some()
                && self
                    .world
                    .get::<MirFiber>(*entity)
                    .zip(self.world.get::<FiberExecution>(*entity))
                    .is_some_and(|(fiber, execution)| {
                        matches!(fiber.state, FiberState::Ready) && execution.wake_tick <= now
                    })
        }) else {
            return;
        };
        if position != 0 {
            let entity = self
                .ready_fibers
                .remove(position)
                .expect("located reusable fiber remains queued");
            self.ready_fibers.push_front(entity);
        }
    }

    fn has_runnable_fiber(&self, now: u64) -> bool {
        self.ready_fibers.iter().any(|entity| {
            self.world
                .get::<MirFiber>(*entity)
                .zip(self.world.get::<FiberExecution>(*entity))
                .is_some_and(|(fiber, execution)| {
                    matches!(fiber.state, FiberState::Ready) && execution.wake_tick <= now
                })
        })
    }

    /// Run at most one fairness pass. Returns `false` when the optional host
    /// deadline expires before the queue snapshot has been drained.
    fn run_ready_pass_until(&mut self, deadline: Option<Instant>) -> bool {
        let now = self.world.resource::<DmClock>().0;
        // A scheduler pass is one profiling unit. Resetting inside the loop
        // discarded every fiber except the last and made startup profiles
        // actively misleading.
        self.reset_execution_profile();
        let queued = self.ready_fibers.len();
        for index in 0..queued {
            // Always allow the first fiber to make progress. Thereafter the
            // wall slice is a real bound between scheduler quanta, rather
            // than a check made only after an arbitrarily large ready queue.
            if index != 0 && deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                return false;
            }
            let Some(entity) = self.ready_fibers.pop_front() else {
                break;
            };
            let Some((procedure, execution)) = self
                .world
                .get::<MirFiber>(entity)
                .zip(self.world.get::<FiberExecution>(entity))
                .and_then(|(fiber, execution)| {
                    matches!(fiber.state, FiberState::Ready)
                        .then_some((fiber.procedure, execution.clone()))
                })
            else {
                continue;
            };
            if execution.wake_tick > now {
                self.ready_fibers.push_back(entity);
                continue;
            }
            let mut fuel = self.scheduler_quantum;
            self.executed_instructions = 0;
            let suspended = self
                .world
                .entity_mut(entity)
                .take::<SuspendedFrames>()
                .map(|suspended| suspended.0);
            let mut frames = match suspended {
                Some(frames) => frames,
                None => match self.root_frame(
                    procedure,
                    execution.arguments,
                    execution.source,
                    execution.usr,
                    execution.block,
                    execution.incoming,
                    execution.stop_before,
                ) {
                    Ok(frame) => vec![frame],
                    Err(error) => {
                        self.world
                            .entity_mut(entity)
                            .get_mut::<MirFiber>()
                            .unwrap()
                            .state = FiberState::Failed(error);
                        continue;
                    }
                },
            };
            self.active_scheduler_deadline = deadline;
            self.active_deadline = self
                .execution_timeout
                .map(|timeout| Instant::now() + timeout);
            let result = self.execute_frames_inner(&mut frames, &mut fuel, true);
            self.active_deadline = None;
            self.active_scheduler_deadline = None;
            match result {
                Ok(FrameRun::Yielded) => {
                    self.world
                        .entity_mut(entity)
                        .insert(SuspendedFrames(frames));
                    // A host wall-slice/fuel boundary is not a DM suspension
                    // point. Production scheduler slices must therefore
                    // resume this same fiber before another DM fiber can
                    // observe its in-procedure state. This is particularly
                    // important while Master.StartProcessing returns from one
                    // stage Loop and immediately enters the next: rotating the
                    // fiber let the failsafe observe the deliberately expired
                    // stack canary and delete a healthy master. Explicit
                    // run_ready() tooling has no wall deadline and retains its
                    // one-pass fairness contract for background fibers.
                    if deadline.is_some() || self.world.get::<ReusableFiber>(entity).is_some() {
                        self.ready_fibers.push_front(entity);
                    } else {
                        self.ready_fibers.push_back(entity);
                    }
                }
                Ok(FrameRun::Sleeping(delay)) => {
                    let wake_tick = now.saturating_add(delay.max(1));
                    let reusable = self.world.get::<ReusableFiber>(entity).is_some();
                    let mut entity_mut = self.world.entity_mut(entity);
                    entity_mut
                        .get_mut::<FiberExecution>()
                        .expect("running fiber has execution state")
                        .wake_tick = wake_tick;
                    entity_mut.insert(SuspendedFrames(frames));
                    // World-thread lifecycle work (notably /client/New) is
                    // represented by reusable fibers. A cooperative sleep in
                    // stoplag must not discard that priority and strand the
                    // connection behind a large population of background
                    // subsystem fibers on its next eligible tick.
                    if reusable {
                        self.ready_fibers.push_front(entity);
                    } else {
                        self.ready_fibers.push_back(entity);
                    }
                }
                Ok(FrameRun::WaitingForPrompt { request, return_to }) => {
                    let prompt_id = loop {
                        self.next_prompt_id = self.next_prompt_id.wrapping_add(1);
                        if self.next_prompt_id != 0
                            && !self.pending_prompts.contains_key(&self.next_prompt_id)
                        {
                            break self.next_prompt_id;
                        }
                    };
                    let event = DmUiEvent::Prompt {
                        prompt_id,
                        recipient: request.recipient,
                        type_mask: request.type_mask,
                        title: request.title,
                        message: request.message,
                        default_value: request.default_value,
                        choices: request.choices,
                    };
                    match self.runtime.ui_event(&mut self.world, event) {
                        Ok(()) => {
                            let mut entity_mut = self.world.entity_mut(entity);
                            entity_mut.insert(SuspendedFrames(frames));
                            entity_mut.get_mut::<MirFiber>().unwrap().state =
                                FiberState::WaitingForInput(prompt_id);
                            self.pending_prompts.insert(prompt_id, (entity, return_to));
                        }
                        Err(error) => {
                            self.cleanup_failed_constructions(&frames);
                            let mut entity_mut = self.world.entity_mut(entity);
                            entity_mut.get_mut::<MirFiber>().unwrap().state =
                                FiberState::Failed(error);
                            entity_mut.remove::<SuspendedFrames>();
                        }
                    }
                }
                Ok(FrameRun::Complete(value)) => {
                    let reusable = self.world.get::<ReusableFiber>(entity).is_some();
                    if self.world.get::<DetachedFiber>(entity).is_some() {
                        self.world.despawn(entity);
                    } else {
                        let mut entity_mut = self.world.entity_mut(entity);
                        entity_mut.get_mut::<MirFiber>().unwrap().state =
                            FiberState::Complete(value);
                        if !reusable {
                            entity_mut.remove::<FiberExecution>();
                        }
                        entity_mut.remove::<SuspendedFrames>();
                    }
                }
                Err(error) => {
                    self.cleanup_failed_constructions(&frames);
                    let reusable = self.world.get::<ReusableFiber>(entity).is_some();
                    if !reusable {
                        const MAX_RETAINED_BACKGROUND_FAILURES: usize = 1024;
                        if self.background_failures.len() == MAX_RETAINED_BACKGROUND_FAILURES {
                            self.background_failures.pop_front();
                        }
                        self.background_failures.push_back(format!(
                            "procedure {procedure} source={:?}: {error}",
                            execution.source
                        ));
                    }
                    if self.world.get::<DetachedFiber>(entity).is_some() {
                        self.world.despawn(entity);
                    } else {
                        let mut entity_mut = self.world.entity_mut(entity);
                        entity_mut.get_mut::<MirFiber>().unwrap().state = FiberState::Failed(error);
                        if !reusable {
                            entity_mut.remove::<FiberExecution>();
                        }
                        entity_mut.remove::<SuspendedFrames>();
                    }
                }
            }
        }
        true
    }

    fn finish_scheduler_tick(&mut self, now: u64) {
        if let Some(started) = self.scheduler_active_started.take() {
            self.scheduler_cpu_elapsed += started.elapsed();
        }
        self.commit_scheduler_tick(now);
    }

    fn commit_scheduler_tick(&mut self, now: u64) {
        // A completed DM tick is the externally observable boundary between
        // fibers. Flushing after every fairness quantum turns appearance
        // propagation into O(quanta * world_size) work during large boots.
        self.flush_appearance_dirty();
        self.advance_deferred_lattice_overlays(now.saturating_add(1));
        self.advance_animations(now.saturating_add(1));
        self.world.resource_mut::<DmClock>().0 += 1;
        let mut world_time = self.world.resource_mut::<DmWorldTime>();
        if world_time.running {
            world_time.elapsed = world_time
                .elapsed
                .saturating_add(self.scheduler_tick_duration);
        }
        self.scheduler_cpu_elapsed = Duration::ZERO;
        self.scheduler_host_maintenance_elapsed = Duration::ZERO;
        // Resident continuations may carry compact list/opaque identities
        // across scheduler ticks. Trace those exact roots: clearing the whole
        // table creates dangling tags, while retaining the whole table leaks
        // every temporary list produced by a long-running world.
        drop(world_time);
        self.reclaim_native_handles(false);
    }

    /// Finish a bounded host CPU slice without committing a DM tick.
    ///
    /// A wall-clock deadline exists only to return control to networking and
    /// the host event loop. Treating it as a completed DM tick makes
    /// `world.time`, sleeps, timers, animations, and failsafe deadlines run at
    /// the host polling frequency. Keep the accumulated tick-usage charge and
    /// resume the exact runnable queue at the same logical clock instead.
    fn finish_scheduler_slice(&mut self, now: u64) {
        if let Some(started) = self.scheduler_active_started.take() {
            self.scheduler_cpu_elapsed += started.elapsed();
        }
        // Non-cooperative code may never inspect `world.tick_usage`. Commit a
        // virtual tick once it has consumed one full DM tick of CPU so due
        // sleepers cannot be starved forever. Short safety slices therefore
        // compose into one tick instead of each becoming a tick.
        if self
            .scheduler_cpu_elapsed
            .saturating_sub(self.scheduler_host_maintenance_elapsed)
            >= self.scheduler_tick_duration
        {
            self.commit_scheduler_tick(now);
        } else {
            self.reclaim_native_handles(false);
        }
    }

    fn advance_animations(&mut self, now: u64) {
        let animated: Vec<_> = self.animated_entities.iter().copied().collect();
        let due: Vec<_> = animated
            .iter()
            .flat_map(|&entity| {
                self.world
                    .get::<DmAnimationQueue>(entity)
                    .into_iter()
                    .flat_map(move |queue| {
                        queue
                            .frames
                            .iter()
                            .filter(move |frame| frame.end_tick <= now)
                            .cloned()
                            .map(move |frame| (entity, frame))
                    })
            })
            .collect();
        for (entity, frame) in due {
            for (name, value) in frame.properties {
                let _ = self.store_field(entity, &name, value);
            }
        }
        for entity in animated {
            if self.world.get::<DmAnimationQueue>(entity).is_none() {
                self.animated_entities.remove(&entity);
                continue;
            }
            let mut entity_mut = self.world.entity_mut(entity);
            let mut queue = entity_mut.get_mut::<DmAnimationQueue>().unwrap();
            queue.frames.retain(|frame| frame.end_tick > now);
            let empty = queue.frames.is_empty();
            drop(queue);
            if empty {
                entity_mut.remove::<DmAnimationQueue>();
                self.animated_entities.remove(&entity);
            }
        }
    }

    pub fn fiber_state(&self, entity: Entity) -> Option<&FiberState> {
        self.world.get::<MirFiber>(entity).map(|fiber| &fiber.state)
    }

    /// Remove a terminal scheduler entity and return its result. Ready or
    /// sleeping fibers remain owned by the scheduler and return `None`.
    pub fn take_finished_fiber(&mut self, entity: Entity) -> Option<FiberState> {
        let state = self.fiber_state(entity)?.clone();
        if matches!(state, FiberState::Ready | FiberState::WaitingForInput(_)) {
            return None;
        }
        self.world.despawn(entity);
        Some(state)
    }

    /// Observe a terminal pooled fiber without despawning its ECS storage.
    pub fn take_finished_reusable_fiber(&self, entity: Entity) -> Option<FiberState> {
        self.world.get::<ReusableFiber>(entity)?;
        let state = self.fiber_state(entity)?.clone();
        matches!(state, FiberState::Complete(_) | FiberState::Failed(_)).then_some(state)
    }

    fn resolve_proc_inline_cached(
        &mut self,
        type_id: u32,
        name: &str,
        override_ordinal: usize,
    ) -> Option<u32> {
        let Some(name_id) = self.native_string_ids.get(name).copied() else {
            return self.runtime.resolve_proc(type_id, name, override_ordinal);
        };
        let key = (type_id, name_id, override_ordinal);
        let runtime = Arc::clone(&self.runtime);
        self.semantic_proc_cache.get_or_insert_with(
            self.semantic_lookup_epoch,
            key,
            |(type_id, _, ordinal)| runtime.resolve_proc(*type_id, name, *ordinal),
        )
    }

    fn resolve_field_inline_cached(&self, type_id: u32, name: &str) -> CachedFieldResolution {
        let resolve = || {
            if let Some(field) = self.runtime.semantic_field(type_id, name) {
                CachedFieldResolution::Semantic(field)
            } else if self
                .runtime
                .visible_field_names(type_id)
                .iter()
                .any(|candidate| candidate == name)
            {
                CachedFieldResolution::Generated(self.runtime.field_token(name))
            } else if let Some(slot) = self.runtime.type_global_id(type_id, name) {
                CachedFieldResolution::StaticGlobal(slot)
            } else {
                // Custom runtimes are allowed to resolve fields without
                // publishing metadata. Cache the routing decision, never a
                // value or a reference into mutable ECS storage.
                CachedFieldResolution::RuntimeFallback
            }
        };
        let Some(name_id) = self.native_string_ids.get(name).copied() else {
            return resolve();
        };
        let key = (type_id, name_id);
        let mut cache = self.semantic_field_cache.borrow_mut();
        cache.get_or_insert_with(self.semantic_lookup_epoch, key, |_| resolve())
    }

    fn procedure(&self, id: u32) -> Result<&mir::Procedure, EcsVmError> {
        self.prepared_procedures
            .get(id as usize)
            .filter(|procedure| procedure.id == id)
            .map(Arc::as_ref)
            .or_else(|| {
                self.prepared_procedures
                    .iter()
                    .find(|procedure| procedure.id == id)
                    .map(Arc::as_ref)
            })
            .ok_or(EcsVmError::UnknownProcedure(id))
    }

    fn prepared_procedure(&self, id: u32) -> Result<Arc<mir::Procedure>, EcsVmError> {
        self.prepared_procedures
            .get(id as usize)
            .filter(|procedure| procedure.id == id)
            .cloned()
            .or_else(|| {
                self.prepared_procedures
                    .iter()
                    .find(|procedure| procedure.id == id)
                    .cloned()
            })
            .ok_or(EcsVmError::UnknownProcedure(id))
    }

    fn procedure_index(&self, id: u32) -> Option<usize> {
        self.prepared_procedures
            .get(id as usize)
            .filter(|procedure| procedure.id == id)
            .map(|_| id as usize)
            .or_else(|| {
                self.prepared_procedures
                    .iter()
                    .position(|procedure| procedure.id == id)
            })
    }

    fn reset_execution_profile(&mut self) {
        if self.profile_interval.is_some() && !self.profile_accumulate {
            self.profile_samples.fill(0);
            self.profile_invocations.fill(0);
            self.profile_locations.clear();
        }
    }

    fn record_invocation(&mut self, procedure_id: u32) {
        if self.profile_interval.is_some()
            && let Some(index) = self.procedure_index(procedure_id)
        {
            self.profile_invocations[index] += 1;
        }
    }

    fn check_native_deadline(
        &self,
        procedure_id: u32,
        block_id: BlockId,
    ) -> Result<(), EcsVmError> {
        if self
            .active_deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            return Err(EcsVmError::Unsupported(format!(
                "execution deadline exceeded at procedure {} block {:?} after {} instructions",
                procedure_id, block_id, self.executed_instructions
            )));
        }
        Ok(())
    }

    /// Commit native safepoint fuel consumption to the VM-wide execution
    /// clock. Counts represent entries, calls, and CFG backedges, not MIR
    /// operations or machine instructions.
    fn record_native_safepoints(
        &mut self,
        procedure_id: u32,
        block_id: BlockId,
        block_index: usize,
        instruction: usize,
        count: usize,
    ) -> Result<(), EcsVmError> {
        if count == 0 {
            return Ok(());
        }
        let before = self.executed_instructions;
        self.executed_instructions = self.executed_instructions.saturating_add(count);
        self.lifetime_native_safepoints =
            self.lifetime_native_safepoints.saturating_add(count as u64);
        let after = self.executed_instructions;
        if let Some(interval) = self.profile_interval
            && let Some(index) = self.procedure_index(procedure_id)
        {
            let samples = after / interval - before / interval;
            if samples > 0 {
                self.profile_samples[index] =
                    self.profile_samples[index].saturating_add(samples as u64);
                *self
                    .profile_locations
                    .entry((procedure_id, block_index, instruction))
                    .or_default() += samples as u64;
            }
        }
        if let Some(interval) = self.progress_interval {
            let reports = after / interval - before / interval;
            if reports > 0 {
                eprintln!(
                    "ECS_EXEC_PROGRESS instructions={} procedure={} block_index={} native_instruction={}",
                    after, procedure_id, block_index, instruction
                );
            }
        }
        self.check_native_deadline(procedure_id, block_id)
    }

    fn execute(
        &mut self,
        procedure_id: u32,
        arguments: Vec<DmValue>,
        source: Option<Entity>,
        fuel: &mut usize,
    ) -> Result<DmValue, EcsVmError> {
        let tagged_arguments = arguments
            .iter()
            .map(|value| match value {
                DmValue::Null => Some(rustydream_jit::NativeValue::Null),
                DmValue::Number(value) => Some(rustydream_jit::NativeValue::Number(*value)),
                DmValue::String(value) => self
                    .module
                    .strings
                    .iter()
                    .position(|candidate| candidate == value)
                    .and_then(|id| u32::try_from(id).ok())
                    .map(rustydream_jit::NativeValue::String),
                DmValue::Type(id) => Some(rustydream_jit::NativeValue::Type(*id)),
                DmValue::Procedure(id) => Some(rustydream_jit::NativeValue::Procedure(*id)),
                DmValue::Resource(id) => Some(rustydream_jit::NativeValue::Resource(*id)),
                _ => None,
            })
            .collect::<Option<Vec<_>>>();
        let native_tagged_entry = !self.native_full_enabled
            && self.native_atomic_enabled
            && (self.native_direct_enabled
                || !self.native_tier.is_direct_call_function(procedure_id))
            && self
                .native_tier
                .accepts_arity(procedure_id, arguments.len())
            && !native::is_native_stub(self.procedure(procedure_id)?)
            && tagged_arguments.is_some()
            && arguments
                .iter()
                .all(|value| matches!(value, DmValue::Number(_) | DmValue::Null));
        if native_tagged_entry {
            let entry = self.procedure(procedure_id)?.entry;
            let block_index =
                Self::block_index(self.procedure(procedure_id)?, procedure_id, entry)?;
            self.check_native_deadline(procedure_id, entry)?;
            let fuel_before = *fuel;
            let poll = self.native_tier.poll_values(
                procedure_id,
                tagged_arguments
                    .as_deref()
                    .expect("tagged eligibility checked"),
                fuel,
            );
            self.record_native_safepoints(
                procedure_id,
                entry,
                block_index,
                0,
                fuel_before.saturating_sub(*fuel),
            )?;
            match poll {
                rustydream_jit::NativePoll::Complete(value) => {
                    self.record_invocation(procedure_id);
                    return self.materialize_native_value(value);
                }
                rustydream_jit::NativePoll::CompleteImplicitReturn => {
                    return Err(EcsVmError::Unsupported(
                        "atomic native entry produced a full-dispatcher completion".into(),
                    ));
                }
                rustydream_jit::NativePoll::Yielded(continuation) => {
                    let mut frame = self.frame_for_call(
                        PendingCall {
                            procedure: procedure_id,
                            arguments,
                            source,
                            continuation: CallContinuation::Value { output_count: None },
                        },
                        None,
                    )?;
                    frame.native_continuation = Some(continuation);
                    return self.execute_frames(&mut vec![frame], fuel);
                }
                rustydream_jit::NativePoll::Deoptimized(continuation) => {
                    let mut frame = self.frame_for_call(
                        PendingCall {
                            procedure: procedure_id,
                            arguments,
                            source,
                            continuation: CallContinuation::Value { output_count: None },
                        },
                        None,
                    )?;
                    self.install_native_deoptimization(&mut frame, &continuation)?;
                    return self.execute_frames(&mut vec![frame], fuel);
                }
                rustydream_jit::NativePoll::HostRequest(continuation) => {
                    let mut frame = self.frame_for_call(
                        PendingCall {
                            procedure: procedure_id,
                            arguments,
                            source,
                            continuation: CallContinuation::Value { output_count: None },
                        },
                        None,
                    )?;
                    self.install_native_host_request(&mut frame, &continuation)?;
                    return self.execute_frames(&mut vec![frame], fuel);
                }
                rustydream_jit::NativePoll::NotCompiled => {}
            }
        }
        if let Some(result) = self.execute_native(procedure_id, &arguments, source, &[])? {
            return Ok(result);
        }
        // OpenDream emits many exact `return null` initializer and New stubs.
        // Their verified body has no observable effects, so avoid allocating
        // an execution frame, value slots, locals, and an args list.
        if native::is_native_stub(self.procedure(procedure_id)?) {
            self.record_invocation(procedure_id);
            return Ok(DmValue::Null);
        }
        let entry = self.procedure(procedure_id)?.entry;
        self.execute_from(
            procedure_id,
            arguments,
            source,
            entry,
            Vec::new(),
            None,
            fuel,
        )
    }

    fn execute_from(
        &mut self,
        procedure_id: u32,
        arguments: Vec<DmValue>,
        source: Option<Entity>,
        block_id: BlockId,
        incoming: Vec<DmValue>,
        stop_before: Option<BlockId>,
        fuel: &mut usize,
    ) -> Result<DmValue, EcsVmError> {
        let root = self.root_frame(
            procedure_id,
            arguments,
            source,
            source,
            block_id,
            incoming,
            stop_before,
        )?;
        let mut frames = vec![root];
        let result = self.execute_frames(&mut frames, fuel);
        if result.is_err() {
            self.cleanup_failed_constructions(&frames);
        }
        result
    }

    fn root_frame(
        &mut self,
        procedure_id: u32,
        mut arguments: Vec<DmValue>,
        source: Option<Entity>,
        usr: Option<Entity>,
        block_id: BlockId,
        mut incoming: Vec<DmValue>,
        stop_before: Option<BlockId>,
    ) -> Result<ExecutionFrame, EcsVmError> {
        self.record_invocation(procedure_id);
        let procedure = self.prepared_procedure(procedure_id)?;
        let args_list_is_live = self
            .procedure_live_args
            .get(procedure_id as usize)
            .copied()
            .unwrap_or_else(|| procedure_needs_live_args(&procedure));
        let args_list = if args_list_is_live {
            DmList::new(arguments.clone())
        } else {
            self.empty_args_list.clone()
        };
        let observed_args_revision = args_list.revision();
        arguments.resize(
            arguments.len().max(procedure.argument_count as usize),
            DmValue::Null,
        );
        let values = Self::block_values(&procedure, procedure_id, block_id, &mut incoming)?;
        let block_index = Self::block_index(&procedure, procedure_id, block_id)?;
        Ok(ExecutionFrame {
            procedure_id,
            procedure,
            arguments,
            source,
            usr,
            block_id,
            block_index,
            incoming,
            stop_before,
            instruction: 0,
            values,
            locals: vec![DmValue::Null; self.procedure(procedure_id)?.local_count as usize],
            enumerators: EnumeratorSlots::default(),
            return_value: DmValue::Null,
            args_list,
            args_list_is_live,
            observed_args_revision,
            return_to: None,
            continuation: CallContinuation::Value { output_count: None },
            detach_on_suspend: false,
            native_continuation: None,
            ordinary_native_resume: None,
            ordinary_native_stack: Vec::new(),
            full_native_continuation: None,
            full_native_arguments: Vec::new(),
            full_native_argument_snapshot: Vec::new(),
            full_native_canonical_spills: ValueSlots(Vec::new()),
            full_native_inline_frames: Vec::new(),
        })
    }

    fn block_values(
        procedure: &mir::Procedure,
        procedure_id: u32,
        block_id: BlockId,
        incoming: &mut Vec<DmValue>,
    ) -> Result<ValueSlots, EcsVmError> {
        let block_index = Self::block_index(procedure, procedure_id, block_id)?;
        let block = &procedure.blocks[block_index];
        if block.parameters.len() != incoming.len() {
            return Err(EcsVmError::Unsupported(
                "block argument arity changed after verification".into(),
            ));
        }
        let mut values = ValueSlots::for_block(block);
        for (parameter, value) in block.parameters.iter().zip(incoming.drain(..)) {
            values.insert(parameter.value, value);
        }
        Ok(values)
    }

    fn block_index(
        procedure: &mir::Procedure,
        procedure_id: u32,
        block_id: BlockId,
    ) -> Result<usize, EcsVmError> {
        let direct = block_id.0 as usize;
        if procedure
            .blocks
            .get(direct)
            .is_some_and(|block| block.id == block_id)
        {
            return Ok(direct);
        }
        procedure
            .blocks
            .iter()
            .position(|block| block.id == block_id)
            .ok_or(EcsVmError::UnknownBlock {
                procedure: procedure_id,
                block: block_id,
            })
    }

    fn enter_frame_block(
        frame: &mut ExecutionFrame,
        block_id: BlockId,
        mut incoming: Vec<DmValue>,
    ) -> Result<(), EcsVmError> {
        let block_index = Self::block_index(&frame.procedure, frame.procedure_id, block_id)?;
        let block = &frame.procedure.blocks[block_index];
        if block.parameters.len() != incoming.len() {
            return Err(EcsVmError::Unsupported(
                "block argument arity changed after verification".into(),
            ));
        }
        frame.values.reset_for_block(block);
        for (parameter, value) in block.parameters.iter().zip(incoming.drain(..)) {
            frame.values.insert(parameter.value, value);
        }
        frame.block_id = block_id;
        frame.block_index = block_index;
        frame.incoming = incoming;
        frame.instruction = 0;
        Ok(())
    }

    fn frame_for_call(
        &mut self,
        call: PendingCall,
        return_to: Option<ValueId>,
    ) -> Result<ExecutionFrame, EcsVmError> {
        let procedure_id = call.procedure;
        trace_procedure_call("frame", procedure_id, &call.arguments);
        self.record_invocation(procedure_id);
        let procedure = self.prepared_procedure(procedure_id)?;
        let mut arguments = call.arguments;
        let args_list_is_live = self
            .procedure_live_args
            .get(procedure_id as usize)
            .copied()
            .unwrap_or_else(|| procedure_needs_live_args(&procedure));
        let args_list = if args_list_is_live {
            DmList::new(arguments.clone())
        } else {
            self.empty_args_list.clone()
        };
        let observed_args_revision = args_list.revision();
        arguments.resize(
            arguments.len().max(procedure.argument_count as usize),
            DmValue::Null,
        );
        let block_id = procedure.entry;
        let mut incoming = Vec::new();
        let values = Self::block_values(&procedure, procedure_id, block_id, &mut incoming)?;
        let block_index = Self::block_index(&procedure, procedure_id, block_id)?;
        Ok(ExecutionFrame {
            procedure_id,
            locals: vec![DmValue::Null; procedure.local_count as usize],
            procedure,
            arguments,
            source: call.source,
            usr: call.source,
            block_id,
            block_index,
            incoming,
            stop_before: None,
            instruction: 0,
            values,
            enumerators: EnumeratorSlots::default(),
            return_value: DmValue::Null,
            args_list,
            args_list_is_live,
            observed_args_revision,
            return_to,
            continuation: call.continuation,
            detach_on_suspend: false,
            native_continuation: None,
            ordinary_native_resume: None,
            ordinary_native_stack: Vec::new(),
            full_native_continuation: None,
            full_native_arguments: Vec::new(),
            full_native_argument_snapshot: Vec::new(),
            full_native_canonical_spills: ValueSlots(Vec::new()),
            full_native_inline_frames: Vec::new(),
        })
    }

    fn execute_frames(
        &mut self,
        frames: &mut Vec<ExecutionFrame>,
        fuel: &mut usize,
    ) -> Result<DmValue, EcsVmError> {
        match self.execute_frames_inner(frames, fuel, false)? {
            FrameRun::Complete(value) => Ok(value),
            FrameRun::Yielded => Err(EcsVmError::BudgetExhausted),
            FrameRun::Sleeping(_) => Err(EcsVmError::Unsupported(
                "sleep() requires resumable scheduler execution".into(),
            )),
            FrameRun::WaitingForPrompt { .. } => Err(EcsVmError::Unsupported(
                "client input requires resumable scheduler execution".into(),
            )),
        }
    }

    fn spawn_suspended_frames(
        &mut self,
        frames: Vec<ExecutionFrame>,
        delay: u64,
    ) -> Result<Entity, EcsVmError> {
        let root = frames.first().ok_or_else(|| {
            EcsVmError::Unsupported("cannot detach an empty asynchronous stack".into())
        })?;
        let procedure = root.procedure_id;
        let source = root.source;
        let usr = root.usr;
        let block = root.block_id;
        let wake_tick = self
            .world
            .resource::<DmClock>()
            .0
            .saturating_add(delay.max(1));
        let entity = self
            .world
            .spawn((
                MirFiber {
                    procedure,
                    state: FiberState::Ready,
                },
                FiberExecution {
                    arguments: Vec::new(),
                    source,
                    usr,
                    block,
                    incoming: Vec::new(),
                    stop_before: None,
                    wake_tick,
                },
                SuspendedFrames(frames),
                DetachedFiber,
            ))
            .id();
        self.ready_fibers.push_back(entity);
        Ok(entity)
    }

    fn execute_frames_inner(
        &mut self,
        frames: &mut Vec<ExecutionFrame>,
        fuel: &mut usize,
        yield_on_budget: bool,
    ) -> Result<FrameRun, EcsVmError> {
        loop {
            // Native calls intentionally bypass MIR fuel, so a native-heavy
            // loop can otherwise run an entire 10k-instruction quantum far
            // beyond the host's network-service slice. Check at the stable
            // call boundary: all call effects have been committed and the
            // frame stack can be resumed without replaying user code.
            if yield_on_budget
                && self
                    .active_scheduler_deadline
                    .is_some_and(|deadline| Instant::now() >= deadline)
            {
                return Ok(FrameRun::Yielded);
            }
            let effect = match self.advance_frame(
                frames.last_mut().expect("execution stack is nonempty"),
                fuel,
            ) {
                Ok(effect) => effect,
                Err(EcsVmError::BudgetExhausted) if yield_on_budget => {
                    return Ok(FrameRun::Yielded);
                }
                Err(error @ EcsVmError::DmRuntime(_)) => {
                    if self.catch_runtime_exception(frames, &error)? {
                        continue;
                    }
                    if let Some(result) = self.abort_current_proc(frames, error, fuel)? {
                        return Ok(FrameRun::Complete(result));
                    }
                    continue;
                }
                Err(
                    error @ (EcsVmError::Unsupported(_)
                    | EcsVmError::UnknownField(_)
                    | EcsVmError::UnknownType(_)
                    | EcsVmError::DivisionByZero),
                ) => {
                    const MAX_DIAGNOSTIC_FRAMES: usize = 64;
                    let omitted = frames.len().saturating_sub(MAX_DIAGNOSTIC_FRAMES);
                    let stack = frames
                        .iter()
                        .skip(omitted)
                        .map(|frame| {
                            let source = frame.source.and_then(|entity| {
                                runtime::entity_type(&self.world, entity)
                                    .ok()
                                    .map(|type_id| {
                                        self.runtime
                                            .type_path(type_id)
                                            .unwrap_or_else(|| format!("type#{type_id}"))
                                    })
                            });
                            format!(
                                "{}:{}{}#{:?}:{}",
                                frame.procedure_id,
                                frame.procedure.name,
                                source.map(|path| format!("@{path}")).unwrap_or_default(),
                                frame.block_id,
                                frame.instruction,
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(" -> ");
                    let locals = frames
                        .last()
                        .map(diagnostic_frame_locals)
                        .unwrap_or_default();
                    let values = frames
                        .last()
                        .map(diagnostic_frame_values)
                        .unwrap_or_default();
                    return Err(EcsVmError::Unsupported(format!(
                        "{error}; call_stack=[{}{}]; top_locals=[{locals}]; top_values=[{values}]",
                        (omitted > 0)
                            .then(|| format!("... {omitted} omitted -> "))
                            .unwrap_or_default(),
                        stack
                    )));
                }
                Err(error) => return Err(error),
            };
            match effect {
                FrameEffect::Call { call, return_to } => {
                    if self.is_sleep_call(&call) {
                        let delay = call
                            .arguments
                            .first()
                            .and_then(|value| match value {
                                DmValue::Number(value) => Some(*value),
                                _ => None,
                            })
                            .filter(|delay| delay.is_finite() && *delay > 0.0)
                            .map(|delay| delay.ceil() as u64)
                            .unwrap_or(1);
                        if let Some(result) = self.complete_call(
                            frames,
                            return_to,
                            call.continuation,
                            DmValue::Null,
                            fuel,
                        )? {
                            return Ok(FrameRun::Complete(result));
                        }
                        if let Some(boundary) =
                            frames.iter().rposition(|frame| frame.detach_on_suspend)
                        {
                            let return_to = frames[boundary].return_to;
                            let continuation = frames[boundary].continuation.clone();
                            let mut detached = frames.split_off(boundary);
                            detached[0].return_to = None;
                            detached[0].continuation =
                                CallContinuation::Value { output_count: None };
                            detached[0].detach_on_suspend = false;
                            self.compact_suspended_native_frames(&mut detached);
                            self.spawn_suspended_frames(detached, delay)?;
                            if let Some(result) = self.complete_call(
                                frames,
                                return_to,
                                continuation,
                                DmValue::Null,
                                fuel,
                            )? {
                                return Ok(FrameRun::Complete(result));
                            }
                            continue;
                        }
                        self.compact_suspended_native_frames(frames);
                        return Ok(FrameRun::Sleeping(delay));
                    }
                    match self.dispatch_call(frames, call, return_to, fuel) {
                        Ok(Some(result)) => return Ok(FrameRun::Complete(result)),
                        Ok(None) => {}
                        Err(error) => {
                            if self.catch_runtime_exception(frames, &error)? {
                                continue;
                            }
                            if matches!(error, EcsVmError::DmRuntime(_)) {
                                if let Some(result) =
                                    self.abort_current_proc(frames, error, fuel)?
                                {
                                    return Ok(FrameRun::Complete(result));
                                }
                                continue;
                            }
                            const MAX_DIAGNOSTIC_FRAMES: usize = 64;
                            let omitted = frames.len().saturating_sub(MAX_DIAGNOSTIC_FRAMES);
                            let stack = frames
                                .iter()
                                .skip(omitted)
                                .map(|frame| {
                                    let source = frame.source.and_then(|entity| {
                                        runtime::entity_type(&self.world, entity).ok().map(
                                            |type_id| {
                                                self.runtime
                                                    .type_path(type_id)
                                                    .unwrap_or_else(|| format!("type#{type_id}"))
                                            },
                                        )
                                    });
                                    format!(
                                        "{}:{}{}#{:?}:{}",
                                        frame.procedure_id,
                                        frame.procedure.name,
                                        source.map(|path| format!("@{path}")).unwrap_or_default(),
                                        frame.block_id,
                                        frame.instruction,
                                    )
                                })
                                .collect::<Vec<_>>()
                                .join(" -> ");
                            let locals = frames
                                .last()
                                .map(diagnostic_frame_locals)
                                .unwrap_or_default();
                            let values = frames
                                .last()
                                .map(diagnostic_frame_values)
                                .unwrap_or_default();
                            return Err(EcsVmError::Unsupported(format!(
                                "{error}; call_stack=[{}{}]; top_locals=[{locals}]; top_values=[{values}]",
                                (omitted > 0)
                                    .then(|| format!("... {omitted} omitted -> "))
                                    .unwrap_or_default(),
                                stack
                            )));
                        }
                    }
                }
                FrameEffect::Prompt { request, return_to } => {
                    self.compact_suspended_native_frames(frames);
                    return Ok(FrameRun::WaitingForPrompt { request, return_to });
                }
                FrameEffect::Return(value) => {
                    let completed = frames.pop().expect("returning frame exists");
                    if let Some(result) = self.complete_call(
                        frames,
                        completed.return_to,
                        completed.continuation,
                        value,
                        fuel,
                    )? {
                        return Ok(FrameRun::Complete(result));
                    }
                }
            }
        }
    }

    fn abort_current_proc(
        &mut self,
        frames: &mut Vec<ExecutionFrame>,
        error: EcsVmError,
        fuel: &mut usize,
    ) -> Result<Option<DmValue>, EcsVmError> {
        let completed = frames.pop().expect("runtime error has an active frame");
        const MAX_RETAINED_RUNTIME_ERRORS: usize = 1024;
        if self.runtime_errors.len() == MAX_RETAINED_RUNTIME_ERRORS {
            self.runtime_errors.pop_front();
        }
        self.runtime_errors.push_back(format!(
            "procedure {} ({}) source={:?}: {error}",
            completed.procedure_id, completed.procedure.name, completed.source
        ));
        self.complete_call(
            frames,
            completed.return_to,
            completed.continuation,
            DmValue::Null,
            fuel,
        )
    }

    /// Unwind to the nearest verified OpenDream exception edge. Host/native
    /// failures are exposed to DM as exception text, while an explicit DM
    /// `throw` preserves its original value.
    fn catch_runtime_exception(
        &mut self,
        frames: &mut Vec<ExecutionFrame>,
        error: &EcsVmError,
    ) -> Result<bool, EcsVmError> {
        let exception = match error {
            EcsVmError::UncaughtThrow(value) => value.clone(),
            EcsVmError::Native { .. } | EcsVmError::DmRuntime(_) => {
                DmValue::String(error.to_string())
            }
            _ => return Ok(false),
        };
        for index in (0..frames.len()).rev() {
            let edge = frames[index].procedure.blocks[frames[index].block_index]
                .exception
                .clone();
            let Some(edge) = edge else {
                continue;
            };
            frames.truncate(index + 1);
            let frame = frames.last_mut().expect("catch frame remains after unwind");
            let incoming = edge
                .arguments
                .iter()
                .map(|value| {
                    frame
                        .values
                        .get(value)
                        .cloned()
                        .ok_or(EcsVmError::MissingValue(*value))
                })
                .collect::<Result<Vec<_>, _>>()?;
            if let Some(local) = edge.exception_local {
                *frame
                    .locals
                    .get_mut(local as usize)
                    .ok_or(EcsVmError::InvalidLocal(local))? = exception;
            }
            // An exception edge may originate from either an instruction or a
            // terminator and therefore is not a normal sequential successor.
            // Drop the stale request and re-enter the same full procedure at
            // the verifier-provided handler block on the next driver poll.
            frame.full_native_continuation = None;
            Self::enter_frame_block(frame, edge.target, incoming)?;
            return Ok(true);
        }
        Ok(false)
    }

    fn is_sleep_call(&self, call: &PendingCall) -> bool {
        self.procedure(call.procedure).is_ok_and(|procedure| {
            procedure.name == "sleep"
                && procedure.argument_count == 1
                && native::is_native_stub(procedure)
        })
    }

    fn materialize_native_value(
        &self,
        value: rustydream_jit::NativeValue,
    ) -> Result<DmValue, EcsVmError> {
        Ok(match value {
            rustydream_jit::NativeValue::Null => DmValue::Null,
            rustydream_jit::NativeValue::Number(value) => DmValue::Number(value),
            rustydream_jit::NativeValue::String(id) => DmValue::String(
                self.module
                    .strings
                    .get(id as usize)
                    .cloned()
                    .ok_or_else(|| {
                        EcsVmError::Unsupported(format!("native string id {id} is out of range"))
                    })?,
            ),
            rustydream_jit::NativeValue::Type(id) => DmValue::Type(id),
            rustydream_jit::NativeValue::Resource(id) => DmValue::Resource(id),
            rustydream_jit::NativeValue::Procedure(id) => DmValue::Procedure(id),
            rustydream_jit::NativeValue::Entity(bits) => {
                let entity = Entity::from_bits(bits);
                if !self.world.entities().contains(entity) {
                    return Err(EcsVmError::InvalidEntity(entity));
                }
                DmValue::Entity(entity)
            }
            rustydream_jit::NativeValue::List(id) => DmValue::List(
                self.native_list_handles
                    .borrow()
                    .get(&id)
                    .cloned()
                    .ok_or_else(|| {
                        EcsVmError::Unsupported(format!("expired native list handle {id}"))
                    })?,
            ),
            rustydream_jit::NativeValue::AssociativeList(id) => DmValue::AssociativeList(
                self.native_list_handles
                    .borrow()
                    .get(&id)
                    .cloned()
                    .ok_or_else(|| {
                        EcsVmError::Unsupported(format!("expired native list handle {id}"))
                    })?,
            ),
            rustydream_jit::NativeValue::Opaque(id) => self
                .native_value_handles
                .borrow()
                .get(&id)
                .cloned()
                .ok_or_else(|| {
                    EcsVmError::Unsupported(format!("expired native opaque value handle {id}"))
                })?,
        })
    }

    fn native_scalar_value(&self, value: &DmValue) -> Option<rustydream_jit::NativeValue> {
        Some(match value {
            DmValue::Null => rustydream_jit::NativeValue::Null,
            DmValue::Number(value) => rustydream_jit::NativeValue::Number(*value),
            DmValue::String(value) => {
                if let Some(id) = self.native_string_ids.get(value) {
                    rustydream_jit::NativeValue::String(*id)
                } else {
                    let id = self.next_native_value_handle.get();
                    self.next_native_value_handle.set(id.saturating_add(1));
                    self.native_value_handles
                        .borrow_mut()
                        .insert(id, DmValue::String(value.clone()));
                    rustydream_jit::NativeValue::Opaque(id)
                }
            }
            DmValue::Type(id) => rustydream_jit::NativeValue::Type(*id),
            DmValue::Resource(id) => rustydream_jit::NativeValue::Resource(*id),
            DmValue::Procedure(id) => rustydream_jit::NativeValue::Procedure(*id),
            DmValue::Entity(entity) => rustydream_jit::NativeValue::Entity(entity.to_bits()),
            DmValue::List(list) => {
                let id = list.identity();
                self.native_list_handles
                    .borrow_mut()
                    .insert(id, list.clone());
                rustydream_jit::NativeValue::List(id)
            }
            DmValue::AssociativeList(list) => {
                let id = list.identity();
                self.native_list_handles
                    .borrow_mut()
                    .insert(id, list.clone());
                rustydream_jit::NativeValue::AssociativeList(id)
            }
            value => {
                let id = self.next_native_value_handle.get();
                self.next_native_value_handle.set(id.saturating_add(1));
                self.native_value_handles
                    .borrow_mut()
                    .insert(id, value.clone());
                rustydream_jit::NativeValue::Opaque(id)
            }
        })
    }

    /// Lossless transport for values the full dispatcher can carry directly.
    /// Lists are registered once by identity so a native local or spill remains
    /// independently materializable after it has crossed a block/call helper
    /// boundary. Values with no compact native representation retain the
    /// an explicit temporary handle. Handle 0 is never emitted: a packed
    /// value must remain independently materializable across calls and block
    /// transfers even when its original canonical SSA slot is no longer live.
    fn full_native_transport_value(&self, value: &DmValue) -> rustydream_jit::NativeValue {
        match value {
            DmValue::Null => rustydream_jit::NativeValue::Null,
            DmValue::Number(value) => rustydream_jit::NativeValue::Number(*value),
            DmValue::String(value) => self
                .native_string_ids
                .get(value)
                .copied()
                .map(rustydream_jit::NativeValue::String)
                .unwrap_or_else(|| {
                    self.native_scalar_value(&DmValue::String(value.clone()))
                        .expect("strings have native transport")
                }),
            DmValue::Type(id) => rustydream_jit::NativeValue::Type(*id),
            DmValue::Resource(id) => rustydream_jit::NativeValue::Resource(*id),
            DmValue::Procedure(id) => rustydream_jit::NativeValue::Procedure(*id),
            DmValue::Entity(entity) => rustydream_jit::NativeValue::Entity(entity.to_bits()),
            DmValue::List(list) => {
                let id = list.identity();
                let mut handles = self.native_list_handles.borrow_mut();
                handles.entry(id).or_insert_with(|| list.clone());
                rustydream_jit::NativeValue::List(id)
            }
            DmValue::AssociativeList(list) => {
                let id = list.identity();
                let mut handles = self.native_list_handles.borrow_mut();
                handles.entry(id).or_insert_with(|| list.clone());
                rustydream_jit::NativeValue::AssociativeList(id)
            }
            value => self
                .native_scalar_value(value)
                .expect("every canonical DM value has a native transport"),
        }
    }

    fn materialize_full_native_return(
        &self,
        frame: &ExecutionFrame,
        value: rustydream_jit::NativeValue,
    ) -> Result<DmValue, EcsVmError> {
        let block = &frame.procedure.blocks[frame.block_index];
        if let Terminator::Return { value: result } = &block.terminator
            && self.native_tier.full_direct_return_value_source(
                frame.procedure_id,
                frame.block_id.0,
                result.0 as usize,
            )
        {
            return Ok(frame.return_value.clone());
        }
        if let Terminator::Return { value: result } = &block.terminator
            && let Some(canonical) = frame.values.get(result)
        {
            if matches!(value, rustydream_jit::NativeValue::Opaque(_))
                || self.full_native_transport_value(canonical) == value
            {
                return Ok(match canonical {
                    // Match the canonical MIR terminator: one-output tuples
                    // are compiler plumbing and are not visible to DM callers.
                    DmValue::Tuple(values) if values.len() == 1 => values[0].clone(),
                    value => value.clone(),
                });
            }
        }
        Ok(match self.materialize_native_value(value)? {
            DmValue::Tuple(mut values) if values.len() == 1 => values.remove(0),
            value => value,
        })
    }

    fn install_native_deoptimization(
        &self,
        frame: &mut ExecutionFrame,
        continuation: &rustydream_jit::NativeContinuation,
    ) -> Result<(), EcsVmError> {
        let target = BlockId(continuation.block.ok_or_else(|| {
            EcsVmError::Unsupported("native deoptimization omitted its target block".into())
        })?);
        let target_block = frame
            .procedure
            .blocks
            .iter()
            .find(|block| block.id == target)
            .ok_or(EcsVmError::UnknownBlock {
                procedure: frame.procedure_id,
                block: target,
            })?;
        if frame.block_id != target {
            let incoming = target_block
                .parameters
                .iter()
                .map(|parameter| {
                    continuation
                        .spills
                        .get(parameter.value.0 as usize)
                        .copied()
                        .flatten()
                        .ok_or_else(|| {
                            EcsVmError::Unsupported(format!(
                                "full native transfer to procedure {} block {:?} omitted parameter {:?}; spill_slots={:?}",
                                frame.procedure_id,
                                target,
                                parameter.value,
                                continuation
                                    .spills
                                    .iter()
                                    .enumerate()
                                    .filter_map(|(index, value)| value.map(|_| index))
                                    .collect::<Vec<_>>()
                            ))
                        })
                        .and_then(|value| self.materialize_native_value(value))
                })
                .collect::<Result<Vec<_>, _>>()?;
            Self::enter_frame_block(frame, target, incoming)?;
        }
        for (index, value) in continuation.spills.iter().copied().enumerate() {
            if let Some(value) = value {
                frame
                    .values
                    .insert(ValueId(index as u32), self.materialize_native_value(value)?);
            }
        }
        for (index, value) in continuation.locals.iter().copied().enumerate() {
            if let Some(value) = value
                && index < frame.locals.len()
            {
                frame.locals[index] = self.materialize_native_value(value)?;
            }
        }
        frame.instruction = continuation.instruction;
        Ok(())
    }

    fn install_full_native_progress(
        &self,
        frame: &mut ExecutionFrame,
        continuation: &mut rustydream_jit::NativeContinuation,
    ) -> Result<(), EcsVmError> {
        let target = BlockId(continuation.block.ok_or_else(|| {
            EcsVmError::Unsupported("full native progress omitted its target block".into())
        })?);
        if frame.block_id != target {
            let target_block = frame
                .procedure
                .blocks
                .iter()
                .find(|block| block.id == target)
                .ok_or(EcsVmError::UnknownBlock {
                    procedure: frame.procedure_id,
                    block: target,
                })?;
            let incoming = target_block
                .parameters
                .iter()
                .map(|parameter| {
                    continuation
                        .spills
                        .get(parameter.value.0 as usize)
                        .copied()
                        .flatten()
                        .ok_or_else(|| {
                            EcsVmError::Unsupported(format!(
                                "full native transfer to procedure {} block {:?} omitted parameter {:?}; spill_slots={:?}",
                                frame.procedure_id,
                                target,
                                parameter.value,
                                continuation
                                    .spills
                                    .iter()
                                    .enumerate()
                                    .filter_map(|(index, value)| value.map(|_| index))
                                    .collect::<Vec<_>>()
                            ))
                        })
                        .and_then(|value| self.materialize_native_value(value))
                })
                .collect::<Result<Vec<_>, _>>()?;
            Self::enter_frame_block(frame, target, incoming)?;
        }
        for (local, source) in std::mem::take(&mut continuation.dirty_locals) {
            let transported = continuation
                .locals
                .get(local)
                .copied()
                .flatten()
                .ok_or_else(|| {
                    EcsVmError::Unsupported(format!(
                        "full native local store omitted transported local {local}"
                    ))
                })?;
            let value = self.materialize_native_value(transported).or_else(|_| {
                frame
                    .values
                    .get(&ValueId(source as u32))
                    .cloned()
                    .or_else(|| {
                        frame
                            .full_native_canonical_spills
                            .get(&ValueId(source as u32))
                            .cloned()
                    })
                    .or_else(|| {
                        self.native_tier
                            .full_direct_argument_source(frame.procedure_id, source)
                            .and_then(|index| frame.arguments.get(index).cloned())
                    })
                    .or_else(|| {
                        self.native_tier
                            .full_direct_local_source(frame.procedure_id, source)
                            .and_then(|index| frame.locals.get(index).cloned())
                    })
                    .ok_or_else(|| {
                        EcsVmError::Unsupported(format!(
                            "full native opaque local store omitted canonical source value {source}"
                        ))
                    })
            })?;
            if local < frame.locals.len() {
                frame.locals[local] = value;
            }
        }
        for index in std::mem::take(&mut continuation.dirty_spills) {
            let Some(value) = continuation.spills.get(index).copied().flatten() else {
                continue;
            };
            if let Some(argument) = self
                .native_tier
                .full_direct_argument_source(frame.procedure_id, index)
                .and_then(|argument| frame.arguments.get(argument))
            {
                frame.values.insert(ValueId(index as u32), argument.clone());
                continue;
            }
            if let Some(local) = self
                .native_tier
                .full_direct_local_source(frame.procedure_id, index)
                .and_then(|local| frame.locals.get(local))
            {
                // A native local load carries identity but deliberately does
                // not clone its canonical list/opaque value into the spill.
                // Recover it from the verifier-recorded local source when the
                // next world helper needs canonical SSA state.
                frame.values.insert(ValueId(index as u32), local.clone());
                continue;
            }
            if self.native_tier.full_direct_return_value_source(
                frame.procedure_id,
                frame.block_id.0,
                index,
            ) {
                let canonical = self.full_native_transport_value(&frame.return_value);
                if canonical == value {
                    frame
                        .values
                        .insert(ValueId(index as u32), frame.return_value.clone());
                    continue;
                }
            }
            match self.materialize_native_value(value) {
                Ok(value) => frame.values.insert(ValueId(index as u32), value),
                Err(_error)
                    if matches!(
                        value,
                        rustydream_jit::NativeValue::Opaque(0)
                            | rustydream_jit::NativeValue::List(_)
                            | rustydream_jit::NativeValue::AssociativeList(_)
                    ) || frame.values.0.get(index).is_some_and(Option::is_some) =>
                {
                    // Host-only markers deliberately have no retained handle;
                    // their canonical value is already present in the frame,
                    // or the marker belongs to a predecessor SSA slot which
                    // is dead after a verified block transfer.
                }
                Err(error) => return Err(error),
            }
        }
        frame.instruction = if continuation
            .host_request
            .is_some_and(|request| request.terminator)
        {
            frame.procedure.blocks[frame.block_index].instructions.len()
        } else {
            continuation.instruction
        };
        Ok(())
    }

    fn install_native_host_request(
        &self,
        frame: &mut ExecutionFrame,
        continuation: &rustydream_jit::NativeContinuation,
    ) -> Result<(), EcsVmError> {
        let request = continuation.host_request.ok_or_else(|| {
            EcsVmError::Unsupported("native host exit omitted its semantic request".into())
        })?;
        if continuation.procedure != frame.procedure_id
            || continuation.block != Some(request.block)
            || request.terminator
            || continuation.instruction != request.instruction
        {
            return Err(EcsVmError::Unsupported(format!(
                "native host request position mismatch: procedure={} block={} instruction={}",
                continuation.procedure, request.block, request.instruction
            )));
        }
        self.install_native_deoptimization(frame, continuation)
    }

    fn compact_suspended_native_frames(&self, frames: &mut [ExecutionFrame]) {
        for frame in frames {
            let Some(continuation) = frame.full_native_continuation.as_mut() else {
                continue;
            };
            let safepoint_instruction = frame.instruction.checked_sub(1);
            let Some(live) = self.native_tier.suspension_live_values(
                frame.procedure_id,
                frame.block_id,
                safepoint_instruction,
            ) else {
                continue;
            };
            let live = live.into_iter().collect::<BTreeSet<_>>();
            self.native_tier
                .compact_full_continuation(continuation, &live);
        }
    }

    /// Poll the complete Cranelift state machine until it reaches the exact
    /// semantic position serviced by this frame. The canonical values remain
    /// in ECS while tagged mirrors travel with the continuation.
    fn enter_full_native_boundary(
        &mut self,
        frame: &mut ExecutionFrame,
        fuel: &mut usize,
    ) -> Result<Option<FrameEffect>, EcsVmError> {
        if !self.native_full_enabled {
            return Ok(None);
        }
        if *fuel == 0 {
            return Err(EcsVmError::BudgetExhausted);
        }
        let ordinary_entry = frame.full_native_continuation.is_none()
            && frame.block_id == frame.procedure.entry
            && frame.instruction == 0;
        self.native_tier
            .promote_atomic_procedure(frame.procedure.as_ref())
            .map_err(|error| {
                EcsVmError::Unsupported(format!(
                    "lazy atomic promotion failed for procedure {}: {error}",
                    frame.procedure_id
                ))
            })?;
        let mut ordinary_graph = Vec::<Arc<mir::Procedure>>::new();
        let ordinary_decided = self
            .native_tier
            .ordinary_effectful_decided(frame.procedure_id);
        let mut ordinary_pending = if ordinary_decided {
            Vec::new()
        } else {
            vec![frame.procedure_id]
        };
        let mut ordinary_seen = BTreeSet::new();
        while let Some(procedure_id) = ordinary_pending.pop() {
            if !ordinary_seen.insert(procedure_id) {
                continue;
            }
            let procedure = self.prepared_procedure(procedure_id)?;
            for callee in procedure
                .blocks
                .iter()
                .flat_map(|block| &block.instructions)
                .filter_map(|instruction| match &instruction.operation {
                    Operation::Call {
                        target: CallTarget::Global(callee),
                        ..
                    } => Some(*callee),
                    _ => None,
                })
            {
                ordinary_pending.push(callee);
            }
            ordinary_graph.push(procedure);
        }
        let ordinary_references = ordinary_graph.iter().map(Arc::as_ref).collect::<Vec<_>>();
        let has_static_call = !ordinary_decided
            && frame.procedure.blocks.iter().any(|block| {
                block.instructions.iter().any(|instruction| {
                    matches!(
                        instruction.operation,
                        Operation::Call {
                            target: CallTarget::Global(_),
                            ..
                        }
                    )
                })
            });
        let has_native_stub_call = !ordinary_decided
            && frame.procedure.blocks.iter().any(|block| {
                block.instructions.iter().any(|instruction| {
                    let Operation::Call {
                        target: CallTarget::Global(procedure),
                        ..
                    } = instruction.operation
                    else {
                        return false;
                    };
                    self.procedure(procedure)
                        .is_ok_and(|procedure| native::is_native_stub(&procedure))
                })
            });
        let promotion_started = (!ordinary_decided)
            .then(|| self.profile_interval.map(|_| Instant::now()))
            .flatten();
        let promotion = if ordinary_decided {
            Ok(false)
        } else if has_static_call {
            self.native_tier
                .promote_ordinary_effectful_group(&ordinary_references)
                .map(|count| count != 0)
        } else {
            self.native_tier
                .promote_ordinary_effectful_procedure(frame.procedure.as_ref())
        };
        let promoted = promotion.map_err(|error| {
            EcsVmError::Unsupported(format!(
                "lazy ordinary call-graph promotion failed for procedure {}: {error}",
                frame.procedure_id
            ))
        })?;
        if promoted {
            if let Some(started) = promotion_started {
                eprintln!(
                    "ORDINARY_PROMOTION root={} graph_procedures={} elapsed_ms={}",
                    frame.procedure_id,
                    ordinary_references.len(),
                    started.elapsed().as_millis()
                );
            }
        }
        if frame.full_native_argument_snapshot != frame.arguments {
            frame.full_native_arguments.clear();
            frame.full_native_arguments.extend(
                frame
                    .arguments
                    .iter()
                    .map(|value| self.full_native_transport_value(value)),
            );
            frame
                .full_native_argument_snapshot
                .clone_from(&frame.arguments);
        }
        let ordinary_compiled = self.native_tier.has_ordinary_effectful(frame.procedure_id);
        if !frame.ordinary_native_stack.is_empty() {
            loop {
                let activation = frame.ordinary_native_stack.remove(0);
                let native_arguments = activation
                    .arguments
                    .iter()
                    .map(|value| self.full_native_transport_value(value))
                    .collect::<Vec<_>>();
                let native_spills = activation
                    .spills
                    .0
                    .iter()
                    .map(|value| {
                        value
                            .as_ref()
                            .map(|value| self.full_native_transport_value(value))
                    })
                    .collect::<Vec<_>>();
                let native_locals = activation
                    .locals
                    .iter()
                    .map(|value| self.full_native_transport_value(value))
                    .collect::<Vec<_>>();
                let mut ordinary_context = FullNativeRuntimeContext {
                    vm: self as *mut EcsVm,
                    frame: frame as *mut ExecutionFrame,
                    error: None,
                    yielded: false,
                    ordinary_captures: Vec::new(),
                    effect: None,
                };
                let ordinary = self.native_tier.resume_ordinary_effectful(
                    activation.procedure_id,
                    &native_arguments,
                    activation.block,
                    activation.instruction,
                    &native_spills,
                    &native_locals,
                    (&mut ordinary_context as *mut FullNativeRuntimeContext).cast(),
                    &FULL_NATIVE_RUNTIME_HELPERS,
                    fuel,
                );
                if let Some(error) = ordinary_context.error {
                    return Err(error);
                }
                if ordinary_context.yielded {
                    ordinary_context
                        .ordinary_captures
                        .append(&mut frame.ordinary_native_stack);
                    frame.ordinary_native_stack = ordinary_context.ordinary_captures;
                    self.ordinary_resume_allocations =
                        self.ordinary_resume_allocations.saturating_add(1);
                    return Err(EcsVmError::BudgetExhausted);
                }
                let rustydream_jit::NativePoll::Complete(value) = ordinary else {
                    frame.ordinary_native_stack.clear();
                    break;
                };
                let value = self.materialize_native_value(value)?;
                let Some(parent) = frame.ordinary_native_stack.first_mut() else {
                    frame.ordinary_native_resume = None;
                    self.ordinary_effectful_invocations =
                        self.ordinary_effectful_invocations.saturating_add(1);
                    self.record_native_safepoints(
                        frame.procedure_id,
                        frame.block_id,
                        frame.block_index,
                        frame.instruction,
                        1,
                    )?;
                    return Ok(Some(FrameEffect::Return(value)));
                };
                let Some(encoded_instruction) = parent.instruction else {
                    return Err(EcsVmError::Unsupported(
                        "ordinary caller activation omitted its after-call instruction".into(),
                    ));
                };
                if encoded_instruction & rustydream_jit::ORDINARY_AFTER_CALL_BIT == 0 {
                    return Err(EcsVmError::Unsupported(
                        "ordinary caller activation did not target an after-call label".into(),
                    ));
                }
                let instruction_index =
                    encoded_instruction & !rustydream_jit::ORDINARY_AFTER_CALL_BIT;
                let procedure = self.prepared_procedure(parent.procedure_id)?;
                let Some(result) = procedure
                    .blocks
                    .iter()
                    .find(|block| block.id.0 == parent.block)
                    .and_then(|block| block.instructions.get(instruction_index))
                    .and_then(|instruction| instruction.result)
                else {
                    return Err(EcsVmError::Unsupported(format!(
                        "ordinary caller result slot is missing for procedure {} block {} instruction {}",
                        parent.procedure_id, parent.block, instruction_index
                    )));
                };
                parent.spills.insert(result, value);
            }
        }
        let mut ordinary_context = FullNativeRuntimeContext {
            vm: self as *mut EcsVm,
            frame: frame as *mut ExecutionFrame,
            error: None,
            yielded: false,
            ordinary_captures: Vec::new(),
            effect: None,
        };
        // A closed non-suspending call graph is one scheduler activation. Its
        // outer entry owns the fuel charge; nested platform-stack calls pass a
        // non-charging entry flag and therefore cannot exhaust into a replay
        // after the caller has performed side effects.
        let ordinary_resume = frame.ordinary_native_resume;
        let ordinary_spills = ordinary_resume.map(|_| {
            let length = frame
                .values
                .0
                .len()
                .max(frame.full_native_canonical_spills.0.len());
            (0..length)
                .map(|index| {
                    frame
                        .full_native_canonical_spills
                        .0
                        .get(index)
                        .and_then(Option::as_ref)
                        .or_else(|| frame.values.0.get(index).and_then(Option::as_ref))
                        .map(|value| self.full_native_transport_value(value))
                })
                .collect::<Vec<_>>()
        });
        let ordinary_locals = ordinary_resume.map(|_| {
            frame
                .locals
                .iter()
                .map(|value| self.full_native_transport_value(value))
                .collect::<Vec<_>>()
        });
        let ordinary = if !ordinary_compiled
            || (!ordinary_entry && ordinary_resume.is_none())
            || has_native_stub_call
        {
            rustydream_jit::NativePoll::NotCompiled
        } else if let (Some(resume), Some(spills), Some(locals)) = (
            ordinary_resume,
            ordinary_spills.as_deref(),
            ordinary_locals.as_deref(),
        ) {
            self.native_tier.resume_ordinary_effectful(
                frame.procedure_id,
                &frame.full_native_arguments,
                resume.block,
                resume.instruction,
                spills,
                locals,
                (&mut ordinary_context as *mut FullNativeRuntimeContext).cast(),
                &FULL_NATIVE_RUNTIME_HELPERS,
                fuel,
            )
        } else {
            self.native_tier.poll_ordinary_effectful(
                frame.procedure_id,
                &frame.full_native_arguments,
                (&mut ordinary_context as *mut FullNativeRuntimeContext).cast(),
                &FULL_NATIVE_RUNTIME_HELPERS,
                fuel,
            )
        };
        if let Some(error) = ordinary_context.error {
            return Err(error);
        }
        if ordinary_context.yielded {
            frame.ordinary_native_stack = ordinary_context.ordinary_captures;
            self.ordinary_resume_allocations = self.ordinary_resume_allocations.saturating_add(1);
            return Err(EcsVmError::BudgetExhausted);
        }
        if let rustydream_jit::NativePoll::Complete(value) = ordinary {
            frame.ordinary_native_resume = None;
            self.ordinary_effectful_invocations =
                self.ordinary_effectful_invocations.saturating_add(1);
            self.record_native_safepoints(
                frame.procedure_id,
                frame.block_id,
                frame.block_index,
                frame.instruction,
                1,
            )?;
            return Ok(Some(FrameEffect::Return(
                self.materialize_native_value(value)?,
            )));
        }
        frame.ordinary_native_resume = None;
        self.native_tier
            .promote_full_procedure(frame.procedure.as_ref())
            .map_err(|error| {
                EcsVmError::Unsupported(format!(
                    "lazy native promotion failed for procedure {}: {error}",
                    frame.procedure_id
                ))
            })?;
        if let Some(request) = frame
            .full_native_continuation
            .as_ref()
            .and_then(|continuation| continuation.host_request)
        {
            let instruction_count = frame.procedure.blocks[frame.block_index].instructions.len();
            let matches = request.block == frame.block_id.0
                && if request.terminator {
                    frame.instruction == instruction_count
                } else {
                    request.instruction == frame.instruction
                };
            if matches {
                // A directly serviced call can complete into another host
                // request without polling Cranelift again. Commit the sparse
                // native results accumulated before/across that call before
                // the canonical helper reads its operands.
                let mut continuation = frame
                    .full_native_continuation
                    .take()
                    .expect("matching request came from a continuation");
                self.install_full_native_progress(frame, &mut continuation)?;
                if !request.terminator {
                    let required = frame
                        .procedure
                        .blocks
                        .iter()
                        .find(|block| block.id.0 == request.block)
                        .and_then(|block| block.instructions.get(request.instruction))
                        .map(|instruction| instruction.operation.values())
                        .unwrap_or_default();
                    for value in required {
                        if frame.values.get(&value).is_none() {
                            if let Ok(canonical) =
                                self.full_native_request_value(frame, &continuation, value)
                            {
                                frame.values.insert(value, canonical);
                            }
                        }
                    }
                }
                frame.full_native_continuation = Some(continuation);
                return Ok(None);
            }
            // Canonical runtime exception/call cleanup may transfer a frame
            // directly to a verifier-provided position. Never execute under a
            // stale native request; rebuild at the authoritative frame PC.
            frame.full_native_continuation = None;
        }
        if frame.full_native_argument_snapshot != frame.arguments {
            frame.full_native_arguments.clear();
            frame.full_native_arguments.extend(
                frame
                    .arguments
                    .iter()
                    .map(|value| self.full_native_transport_value(value)),
            );
            frame
                .full_native_argument_snapshot
                .clone_from(&frame.arguments);
        }
        let mut continuation = if let Some(continuation) = frame.full_native_continuation.take() {
            Some(continuation)
        } else {
            self.native_continuation_allocations =
                self.native_continuation_allocations.saturating_add(1);
            let instruction_count = frame.procedure.blocks[frame.block_index].instructions.len();
            let continuation = self
                .native_tier
                .begin_full_continuation(
                    frame.procedure_id,
                    &frame.full_native_arguments,
                    frame.block_id.0,
                    frame.instruction,
                    frame.instruction == instruction_count,
                )
                .ok_or_else(|| {
                    EcsVmError::Unsupported(format!(
                        "verified procedure {} has no full native position at block {:?} instruction {}",
                        frame.procedure_id, frame.block_id, frame.instruction
                    ))
                })?;
            Some(continuation)
        };
        if let Some(continuation) = continuation.as_mut()
            && continuation.native_slots.is_empty()
            && continuation.locals.is_empty()
        {
            continuation.locals = frame
                .locals
                .iter()
                .map(|value| Some(self.full_native_transport_value(value)))
                .collect();
        }
        if let Some(continuation) = continuation.as_mut() {
            let return_value = self.full_native_transport_value(&frame.return_value);
            if !self
                .native_tier
                .synchronize_full_return_value(continuation, return_value)
            {
                return Err(EcsVmError::Unsupported(
                    "full native return-value synchronization lost its procedure".into(),
                ));
            }
        }
        loop {
            let fuel_before = *fuel;
            let mut runtime_context = FullNativeRuntimeContext {
                vm: self as *mut EcsVm,
                frame: frame as *mut ExecutionFrame,
                error: None,
                yielded: false,
                ordinary_captures: Vec::new(),
                effect: None,
            };
            let poll = self.native_tier.poll_full_values_with_runtime(
                frame.procedure_id,
                &frame.full_native_arguments,
                continuation,
                fuel,
                (&mut runtime_context as *mut FullNativeRuntimeContext).cast(),
                Some(&FULL_NATIVE_RUNTIME_HELPERS),
            );
            if let Some(error) = runtime_context.error {
                return Err(error);
            }
            self.record_native_safepoints(
                frame.procedure_id,
                frame.block_id,
                frame.block_index,
                frame.instruction,
                fuel_before.saturating_sub(*fuel),
            )?;
            let rustydream_jit::NativePoll::HostRequest(mut polled_continuation) = poll else {
                return match poll {
                    rustydream_jit::NativePoll::NotCompiled => {
                        Err(EcsVmError::Unsupported(format!(
                            "verified procedure {} has no full native state at block {:?} instruction {}",
                            frame.procedure_id, frame.block_id, frame.instruction
                        )))
                    }
                    rustydream_jit::NativePoll::Yielded(mut continuation) => {
                        // A scheduler yield is the persistence boundary for a
                        // native frame. Commit sparse dirty state while its
                        // identity handles are live; the tick boundary may then
                        // trim the transient handle table without losing list
                        // or opaque provenance.
                        self.install_full_native_progress(frame, &mut continuation)?;
                        frame.full_native_continuation = Some(continuation);
                        Err(EcsVmError::BudgetExhausted)
                    }
                    rustydream_jit::NativePoll::Complete(value) => Ok(Some(FrameEffect::Return(
                        self.materialize_full_native_return(frame, value)?,
                    ))),
                    rustydream_jit::NativePoll::CompleteImplicitReturn => {
                        Ok(Some(FrameEffect::Return(frame.return_value.clone())))
                    }
                    other => Err(EcsVmError::Unsupported(format!(
                        "unexpected full native poll result {other:?}"
                    ))),
                };
            };
            let request = polled_continuation
                .host_request
                .expect("host request poll carries request");
            if let Some(OperationEffect::Call(call)) = runtime_context.effect {
                let state = polled_continuation.native_state.ok_or_else(|| {
                    EcsVmError::Unsupported(
                        "resolved native call boundary omitted its native state".into(),
                    )
                })?;
                let (_, result, _, _) = self
                    .native_tier
                    .full_resolved_create_object(frame.procedure_id, state)
                    .ok_or_else(|| {
                        EcsVmError::Unsupported(format!(
                            "resolved native call boundary has no construction descriptor at state {state}"
                        ))
                    })?;
                let block_index = Self::block_index(
                    &frame.procedure,
                    frame.procedure_id,
                    BlockId(request.block),
                )?;
                frame.block_id = BlockId(request.block);
                frame.block_index = block_index;
                frame.instruction = request.instruction.saturating_add(1);
                frame.full_native_continuation = Some(polled_continuation);
                return Ok(Some(FrameEffect::Call {
                    call,
                    return_to: Some(ValueId(result as u32)),
                }));
            }
            let requested_operation = (!request.terminator).then(|| {
                frame
                    .procedure
                    .blocks
                    .iter()
                    .find(|block| block.id.0 == request.block)
                    .expect("native request block belongs to the verified procedure")
                    .instructions[request.instruction]
                    .operation
                    .clone()
            });
            if let Some(Operation::Call {
                target: CallTarget::Global(procedure),
                arguments: call_arguments,
            }) = requested_operation.as_ref()
            {
                let call_arguments = match call_arguments {
                    CallArguments::None => Some(Vec::new()),
                    CallArguments::Positional(values) => Some(
                        values
                            .iter()
                            .map(|value| {
                                self.full_native_request_value(frame, &polled_continuation, *value)
                            })
                            .collect::<Result<Vec<_>, _>>()?,
                    ),
                    CallArguments::ForwardCurrent => Some(frame.args_list.values()),
                    CallArguments::ArgList(value) => {
                        let value =
                            self.full_native_request_value(frame, &polled_continuation, *value)?;
                        Some(arg_list_values(&value)?)
                    }
                    CallArguments::Keyed(_) => None,
                };
                if let Some(call_arguments) = call_arguments {
                    let block_index = Self::block_index(
                        &frame.procedure,
                        frame.procedure_id,
                        BlockId(request.block),
                    )?;
                    frame.block_id = BlockId(request.block);
                    frame.block_index = block_index;
                    frame.instruction = request.instruction.saturating_add(1);
                    frame.full_native_continuation = Some(polled_continuation);
                    return Ok(Some(FrameEffect::Call {
                        call: PendingCall {
                            procedure: *procedure,
                            arguments: call_arguments,
                            source: frame.source,
                            continuation: CallContinuation::Value { output_count: None },
                        },
                        return_to: frame.procedure.blocks[block_index].instructions
                            [request.instruction]
                            .result,
                    }));
                }
            }
            if request.terminator {
                let requested_terminator = frame
                    .procedure
                    .blocks
                    .iter()
                    .find(|block| block.id.0 == request.block)
                    .expect("native request block belongs to the verified procedure")
                    .terminator
                    .clone();
                if let Terminator::OpenDreamBranch {
                    opcode: 0x3b,
                    operands,
                    fallthrough,
                    fallthrough_arguments,
                    target,
                    target_arguments,
                    ..
                } = requested_terminator
                {
                    let id = operands
                        .iter()
                        .find_map(|operand| match operand {
                            OpenDreamOperand::Enumerator(id) => Some(*id),
                            _ => None,
                        })
                        .ok_or_else(|| EcsVmError::Unsupported("Enumerate has no id".into()))?;
                    let next = frame.enumerators.get_mut(&id).and_then(|(items, index)| {
                        let value = items.get(*index).cloned();
                        *index += usize::from(value.is_some());
                        value
                    });
                    let (selected_target, selected_arguments) = if let Some(value) = next {
                        let value = match value {
                            DmValue::Tuple(pair) => {
                                pair.into_iter().next().unwrap_or(DmValue::Null)
                            }
                            value => value,
                        };
                        let (kind, payload) = operands
                            .iter()
                            .find_map(|operand| match operand {
                                OpenDreamOperand::Reference { kind, payload } => {
                                    Some((*kind, *payload))
                                }
                                _ => None,
                            })
                            .ok_or_else(|| {
                                EcsVmError::Unsupported("Enumerate has no output".into())
                            })?;
                        match (kind, payload) {
                            (9, Some(index)) => {
                                *frame
                                    .locals
                                    .get_mut(index as usize)
                                    .ok_or(EcsVmError::InvalidLocal(index as u8))? = value.clone();
                                let native = self.full_native_transport_value(&value);
                                if !self.native_tier.synchronize_full_local(
                                    &mut polled_continuation,
                                    index as usize,
                                    native,
                                ) {
                                    return Err(EcsVmError::Unsupported(
                                        "native enumerator lost its local slot".into(),
                                    ));
                                }
                            }
                            (10, Some(index)) => self.store_global(index, value)?,
                            _ => {
                                // Argument and field destinations need their
                                // canonical mutation hooks and remain on the
                                // general semantic terminator path.
                                self.install_full_native_progress(frame, &mut polled_continuation)?;
                                frame.full_native_continuation = Some(polled_continuation);
                                return Ok(None);
                            }
                        }
                        (fallthrough, fallthrough_arguments)
                    } else {
                        (target, target_arguments)
                    };
                    let incoming = selected_arguments
                        .iter()
                        .zip(
                            &frame
                                .procedure
                                .blocks
                                .iter()
                                .find(|block| block.id == selected_target)
                                .ok_or(EcsVmError::UnknownBlock {
                                    procedure: frame.procedure_id,
                                    block: selected_target,
                                })?
                                .parameters,
                        )
                        .map(|(value, parameter)| {
                            let native = polled_continuation
                                .spills
                                .get(value.0 as usize)
                                .copied()
                                .flatten()
                                .or_else(|| {
                                    self.full_native_resident_value(
                                        frame,
                                        &polled_continuation,
                                        *value,
                                    )
                                })
                                .ok_or(EcsVmError::MissingValue(*value))?;
                            Ok((parameter.value.0, native))
                        })
                        .collect::<Result<Vec<_>, EcsVmError>>()?;
                    continuation = Some(
                        self.native_tier
                            .complete_full_terminator(
                                polled_continuation,
                                selected_target.0,
                                &incoming,
                            )
                            .ok_or_else(|| {
                                EcsVmError::Unsupported(
                                    "native enumerator transfer did not match MIR".into(),
                                )
                            })?,
                    );
                    continue;
                }
            }
            let direct_result = match requested_operation.as_ref() {
                Some(Operation::Load {
                    place: Place::Global(index),
                }) => Some(Some(
                    self.world
                        .resource::<DmGlobals>()
                        .0
                        .get(*index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidGlobal(*index))?,
                )),
                Some(Operation::Load {
                    place: Place::Index { collection, key },
                }) => {
                    let collection =
                        self.full_native_request_value(frame, &polled_continuation, *collection)?;
                    let key = self.full_native_request_value(frame, &polled_continuation, *key)?;
                    Some(Some(self.list_get(&collection, &key)?))
                }
                Some(Operation::Store {
                    place: Place::Global(index),
                    value,
                }) => {
                    let value =
                        self.full_native_request_value(frame, &polled_continuation, *value)?;
                    self.store_global(*index, value)?;
                    Some(None)
                }
                Some(Operation::Store {
                    place: Place::Index { collection, key },
                    value,
                }) => {
                    let collection =
                        self.full_native_request_value(frame, &polled_continuation, *collection)?;
                    let key = self.full_native_request_value(frame, &polled_continuation, *key)?;
                    let value =
                        self.full_native_request_value(frame, &polled_continuation, *value)?;
                    self.list_set(&collection, key, value)?;
                    Some(None)
                }
                Some(Operation::OpenDream {
                    opcode: 0x06,
                    operands,
                    inputs,
                    output_count,
                }) => {
                    let (kind, payload) = operands
                        .iter()
                        .find_map(|operand| match operand {
                            OpenDreamOperand::Reference { kind, payload } => {
                                Some((*kind, *payload))
                            }
                            _ => None,
                        })
                        .ok_or_else(|| {
                            EcsVmError::Unsupported(
                                "native PushReferenceValue has no reference".into(),
                            )
                        })?;
                    let mut cursor = 0;
                    let value = self.full_native_reference_value(
                        frame,
                        &polled_continuation,
                        kind,
                        payload,
                        inputs,
                        &mut cursor,
                        true,
                    )?;
                    Some(normalize_opendream_result(Some(value), *output_count)?)
                }
                Some(Operation::OpenDream {
                    opcode: 0x87,
                    operands,
                    inputs,
                    output_count,
                }) => {
                    let mut cursor = 0;
                    let mut values = Vec::with_capacity(*output_count as usize);
                    for operand in operands {
                        let OpenDreamOperand::Reference { kind, payload } = operand else {
                            continue;
                        };
                        values.push(self.full_native_reference_value(
                            frame,
                            &polled_continuation,
                            *kind,
                            *payload,
                            inputs,
                            &mut cursor,
                            false,
                        )?);
                    }
                    Some(normalize_opendream_result(
                        Some(DmValue::Tuple(values)),
                        *output_count,
                    )?)
                }
                Some(Operation::OpenDream {
                    opcode: 0x69,
                    inputs,
                    output_count,
                    ..
                }) => {
                    let owner = inputs
                        .first()
                        .copied()
                        .map(|value| {
                            self.full_native_request_value(frame, &polled_continuation, value)
                        })
                        .transpose()?
                        .unwrap_or(DmValue::Null);
                    let key = inputs
                        .get(1)
                        .copied()
                        .map(|value| {
                            self.full_native_request_value(frame, &polled_continuation, value)
                        })
                        .transpose()?
                        .unwrap_or(DmValue::Null);
                    let value = match owner {
                        DmValue::List(list) | DmValue::AssociativeList(list) => list.get(&key),
                        DmValue::String(text) | DmValue::TypePath(text) => {
                            let index = match key {
                                DmValue::Number(value)
                                    if value.is_finite()
                                        && value.fract() == 0.0
                                        && value >= 1.0 =>
                                {
                                    value as usize
                                }
                                _ => 0,
                            };
                            if index == 0 {
                                DmValue::Null
                            } else {
                                text.chars()
                                    .nth(index - 1)
                                    .map(|character| DmValue::String(character.to_string()))
                                    .unwrap_or(DmValue::Null)
                            }
                        }
                        DmValue::Null => DmValue::Null,
                        other => {
                            return Err(EcsVmError::Unsupported(format!(
                                "native DereferenceIndex on {other:?}"
                            )));
                        }
                    };
                    Some(normalize_opendream_result(Some(value), *output_count)?)
                }
                Some(Operation::OpenDream {
                    opcode: 0x86,
                    operands,
                    inputs,
                    output_count,
                }) => {
                    let (kind, payload) = operands
                        .iter()
                        .find_map(|operand| match operand {
                            OpenDreamOperand::Reference { kind, payload } => {
                                Some((*kind, *payload))
                            }
                            _ => None,
                        })
                        .ok_or_else(|| {
                            EcsVmError::Unsupported("native dereference has no owner".into())
                        })?;
                    let mut cursor = 0;
                    let owner = self.full_native_reference_value(
                        frame,
                        &polled_continuation,
                        kind,
                        payload,
                        inputs,
                        &mut cursor,
                        false,
                    )?;
                    let name = operands
                        .iter()
                        .find_map(|operand| match operand {
                            OpenDreamOperand::String(id) => {
                                self.module.strings.get(*id as usize).map(String::as_str)
                            }
                            _ => None,
                        })
                        .ok_or_else(|| {
                            EcsVmError::UnknownField("native dereference string".into())
                        })?;
                    // Module strings are immutable for the VM lifetime. Keep
                    // only a pointer across the mutable field helper so this
                    // hot opcode does not allocate a String on every read.
                    let name = name as *const str;
                    let name = unsafe { &*name };
                    let value = match owner {
                        DmValue::Entity(entity) if name == "transform" => {
                            self.dereference_expression_field(entity, &name)?
                        }
                        DmValue::Entity(entity) => self.dereference_field(entity, &name)?,
                        DmValue::Type(type_id) if name == "type" => DmValue::Type(type_id),
                        DmValue::Type(type_id) if name == "parent_type" => self
                            .runtime
                            .parent_type_id(type_id)
                            .map(DmValue::Type)
                            .unwrap_or(DmValue::Null),
                        DmValue::Type(type_id) => self
                            .runtime
                            .initial_field(type_id, &name)
                            .unwrap_or(DmValue::Null),
                        DmValue::List(list) | DmValue::AssociativeList(list) if name == "len" => {
                            DmValue::Number(list.len() as f64)
                        }
                        DmValue::Procedure(procedure) => self
                            .runtime
                            .procedure_field(procedure, &name)
                            .ok_or_else(|| {
                                EcsVmError::Unsupported(format!(
                                    "unknown procedure field `{name}` on procedure {procedure}"
                                ))
                            })?,
                        DmValue::Null => DmValue::Null,
                        value => {
                            return Err(EcsVmError::Unsupported(format!(
                                "native dereference {name} on {value:?}"
                            )));
                        }
                    };
                    Some(normalize_opendream_result(Some(value), *output_count)?)
                }
                Some(Operation::OpenDream {
                    opcode: 0x95,
                    operands,
                    inputs,
                    output_count,
                }) => {
                    let expected = operands
                        .iter()
                        .find_map(|operand| match operand {
                            OpenDreamOperand::Type(id) => Some(*id),
                            _ => None,
                        })
                        .ok_or_else(|| {
                            EcsVmError::Unsupported("native IsTypeDirect has no type".into())
                        })?;
                    let value = inputs
                        .first()
                        .copied()
                        .map(|value| {
                            self.full_native_request_value(frame, &polled_continuation, value)
                        })
                        .transpose()?
                        .unwrap_or(DmValue::Null);
                    let matches = self.value_is_subtype(&value, expected)?;
                    Some(normalize_opendream_result(
                        Some(DmValue::Number(matches as u8 as f64)),
                        *output_count,
                    )?)
                }
                Some(Operation::OpenDream {
                    opcode: 0x97,
                    operands,
                    inputs,
                    output_count,
                }) => {
                    let (kind, payload) = operands
                        .iter()
                        .find_map(|operand| match operand {
                            OpenDreamOperand::Reference { kind, payload } => {
                                Some((*kind, *payload))
                            }
                            _ => None,
                        })
                        .ok_or_else(|| {
                            EcsVmError::Unsupported(
                                "native ReturnReferenceValue has no reference".into(),
                            )
                        })?;
                    let mut cursor = 0;
                    let value = self.full_native_reference_value(
                        frame,
                        &polled_continuation,
                        kind,
                        payload,
                        inputs,
                        &mut cursor,
                        false,
                    )?;
                    Some(normalize_opendream_result(Some(value), *output_count)?)
                }
                Some(Operation::OpenDream {
                    opcode: 0x3c,
                    operands,
                    output_count: 0,
                    ..
                }) => {
                    if let Some(id) = operands.iter().find_map(|operand| match operand {
                        OpenDreamOperand::Enumerator(id) => Some(*id),
                        _ => None,
                    }) {
                        frame.enumerators.remove(&id);
                    }
                    Some(None)
                }
                _ => None,
            };
            if let Some(result) = direct_result {
                let native_result = result
                    .as_ref()
                    .map(|value| self.full_native_transport_value(value));
                if let Some(result_id) = frame.procedure.blocks[Self::block_index(
                    &frame.procedure,
                    frame.procedure_id,
                    BlockId(request.block),
                )?]
                .instructions[request.instruction]
                    .result
                    && let Some(canonical) = result.as_ref()
                {
                    // Commit the single helper result canonically as well as
                    // feeding its tagged mirror back to Cranelift. This is not
                    // frame reconstruction: it is one result write, and it
                    // guarantees an immediately following semantic terminator
                    // can consume the value even before a sparse dirty flush.
                    frame.values.insert(result_id, canonical.clone());
                    frame
                        .full_native_canonical_spills
                        .insert(result_id, canonical.clone());
                }
                continuation = Some(
                    self.native_tier
                        .complete_full_instruction(polled_continuation, native_result)
                        .ok_or_else(|| {
                            EcsVmError::Unsupported(format!(
                                "direct native helper result did not match request {request:?}"
                            ))
                        })?,
                );
                continue;
            }
            let mut continuation = polled_continuation;
            if self.profile_interval.is_some() {
                let request_block = frame
                    .procedure
                    .blocks
                    .iter()
                    .find(|block| block.id.0 == request.block)
                    .expect("native request block belongs to the verified procedure");
                let operation = if request.terminator {
                    let terminator = &request_block.terminator;
                    match terminator {
                        Terminator::OpenDreamBranch { opcode, .. } => {
                            format!("terminator:OpenDreamBranch:0x{opcode:02x}")
                        }
                        terminator => {
                            let debug = format!("{terminator:?}");
                            format!(
                                "terminator:{}",
                                debug.split([' ', '{', '(']).next().unwrap_or("unknown")
                            )
                        }
                    }
                } else {
                    let operation = &request_block.instructions[request.instruction].operation;
                    match operation {
                        Operation::OpenDream {
                            opcode, operands, ..
                        } => operands
                            .iter()
                            .find_map(|operand| match operand {
                                OpenDreamOperand::Reference { kind, .. } => Some(*kind),
                                _ => None,
                            })
                            .map_or_else(
                                || format!("opendream:0x{opcode:02x}"),
                                |kind| format!("opendream:0x{opcode:02x}:ref{kind}"),
                            ),
                        Operation::Load { place } => format!(
                            "Load:{}",
                            match place {
                                Place::Argument(_) => "Argument",
                                Place::Local(_) => "Local",
                                Place::Global(_) => "Global",
                                Place::Field { .. } => "Field",
                                Place::Index { .. } => "Index",
                            }
                        ),
                        Operation::Store { place, .. } => format!(
                            "Store:{}",
                            match place {
                                Place::Argument(_) => "Argument",
                                Place::Local(_) => "Local",
                                Place::Global(_) => "Global",
                                Place::Field { .. } => "Field",
                                Place::Index { .. } => "Index",
                            }
                        ),
                        Operation::Binary { operation, .. } => format!("binary:{operation:?}"),
                        Operation::Unary { operation, .. } => format!("unary:{operation:?}"),
                        Operation::Call { target, arguments } => {
                            let shape = match arguments {
                                CallArguments::None => "none",
                                CallArguments::Positional(_) => "positional",
                                CallArguments::ForwardCurrent => "forward",
                                CallArguments::ArgList(_) => "arglist",
                                CallArguments::Keyed(_) => "keyed",
                            };
                            format!("Call:{target:?}:{shape}")
                        }
                        operation => {
                            let debug = format!("{operation:?}");
                            debug
                                .split([' ', '{', '('])
                                .next()
                                .unwrap_or("unknown")
                                .to_owned()
                        }
                    }
                };
                *self.native_host_requests.entry(operation).or_default() += 1;
            }
            // Directly lowered states may have advanced across several MIR
            // instructions before reaching this semantic exit. Reinject their
            // tagged SSA results and authoritative PC before servicing the host
            // request so ECS remains the canonical semantic store.
            self.install_full_native_progress(frame, &mut continuation)?;
            if request.terminator {
                let required = frame
                    .procedure
                    .blocks
                    .iter()
                    .find(|block| block.id.0 == request.block)
                    .map(|block| match &block.terminator {
                        Terminator::Branch {
                            condition,
                            true_arguments,
                            false_arguments,
                            ..
                        } => std::iter::once(*condition)
                            .chain(true_arguments.iter().copied())
                            .chain(false_arguments.iter().copied())
                            .collect::<Vec<_>>(),
                        Terminator::OpenDreamBranch {
                            inputs,
                            condition,
                            fallthrough_arguments,
                            target_arguments,
                            ..
                        } => inputs
                            .iter()
                            .copied()
                            .chain(condition.iter().copied())
                            .chain(fallthrough_arguments.iter().copied())
                            .chain(target_arguments.iter().copied())
                            .collect::<Vec<_>>(),
                        Terminator::Jump { arguments, .. } => arguments.clone(),
                        Terminator::Return { value } => vec![*value],
                        _ => Vec::new(),
                    })
                    .unwrap_or_default();
                for value in required {
                    if frame.values.get(&value).is_some() {
                        continue;
                    }
                    if let Some(native) = self
                        .native_tier
                        .full_resident_value(&continuation, value.0 as usize)
                        && let Ok(canonical) = self.materialize_native_value(native)
                    {
                        frame.values.insert(value, canonical);
                    }
                }
            } else {
                let required = frame
                    .procedure
                    .blocks
                    .iter()
                    .find(|block| block.id.0 == request.block)
                    .and_then(|block| block.instructions.get(request.instruction))
                    .map(|instruction| instruction.operation.values())
                    .unwrap_or_default();
                for value in required {
                    if frame.values.get(&value).is_some() {
                        continue;
                    }
                    if let Ok(canonical) =
                        self.full_native_request_value(frame, &continuation, value)
                    {
                        frame.values.insert(value, canonical);
                    }
                }
            }
            let instruction_count = frame.procedure.blocks[frame.block_index].instructions.len();
            let position_matches = request.block == frame.block_id.0
                && if request.terminator {
                    frame.instruction == instruction_count
                } else {
                    request.instruction == frame.instruction
                };
            if !position_matches {
                return Err(EcsVmError::Unsupported(format!(
                    "full native position mismatch: native={request:?} frame=({:?}, {})",
                    frame.block_id, frame.instruction
                )));
            }
            frame.full_native_continuation = Some(continuation);
            return Ok(None);
        }
    }

    fn full_native_request_value(
        &self,
        frame: &ExecutionFrame,
        continuation: &rustydream_jit::NativeContinuation,
        value: ValueId,
    ) -> Result<DmValue, EcsVmError> {
        let transported = continuation
            .spills
            .get(value.0 as usize)
            .copied()
            .flatten()
            .or_else(|| self.full_native_resident_value(frame, continuation, value));
        let canonical = || {
            frame
                .values
                .get(&value)
                .cloned()
                .or_else(|| frame.full_native_canonical_spills.get(&value).cloned())
                .or_else(|| {
                    self.native_tier
                        .full_direct_argument_source(frame.procedure_id, value.0 as usize)
                        .and_then(|index| frame.arguments.get(index).cloned())
                })
                .or_else(|| {
                    self.native_tier
                        .full_direct_local_source(frame.procedure_id, value.0 as usize)
                        .and_then(|index| frame.locals.get(index).cloned())
                })
        };
        match transported {
            Some(transported) => self
                .materialize_native_value(transported)
                .or_else(|_| canonical().ok_or(EcsVmError::MissingValue(value))),
            None => canonical().ok_or_else(|| {
                EcsVmError::Unsupported(format!(
                    "persistent native helper missing value {value:?} in procedure {} at block {:?} instruction {}; transported={:?} canonical={:?}",
                    frame.procedure_id,
                    continuation.block,
                    continuation.instruction,
                    continuation
                        .spills
                        .iter()
                        .enumerate()
                        .filter_map(|(index, value)| value.map(|_| index))
                        .collect::<Vec<_>>(),
                    frame
                        .values
                        .0
                        .iter()
                        .enumerate()
                        .filter_map(|(index, value)| value.as_ref().map(|_| index))
                        .collect::<Vec<_>>()
                ))
            }),
        }
    }

    unsafe fn full_native_runtime_value(
        &self,
        frame: &ExecutionFrame,
        slots: *const f64,
        tags: *const u8,
        value: ValueId,
    ) -> Result<DmValue, EcsVmError> {
        let payload = unsafe { *slots.add(value.0 as usize) };
        let tag = unsafe { *tags.add(value.0 as usize) };
        rustydream_jit::decode_native_value(payload, tag)
            .and_then(|value| self.materialize_native_value(value).ok())
            .or_else(|| frame.full_native_canonical_spills.get(&value).cloned())
            .or_else(|| frame.values.get(&value).cloned())
            .or_else(|| {
                self.native_tier
                    .full_direct_argument_source(frame.procedure_id, value.0 as usize)
                    .and_then(|index| frame.arguments.get(index).cloned())
            })
            .or_else(|| {
                self.native_tier
                    .full_direct_local_source(frame.procedure_id, value.0 as usize)
                    .and_then(|index| frame.locals.get(index).cloned())
            })
            .ok_or_else(|| {
                EcsVmError::Unsupported(format!(
                    "missing native MIR value {value:?} (payload={payload:?}, tag={tag}, canonical_spill={})",
                    frame.full_native_canonical_spills.get(&value).is_some()
                ))
            })
    }

    unsafe fn full_native_runtime_reference_value(
        &mut self,
        frame: &ExecutionFrame,
        slots: *const f64,
        tags: *const u8,
        kind: u8,
        payload: Option<u32>,
        inputs: &[ValueId],
        cursor: &mut usize,
        expression_field: bool,
    ) -> Result<DmValue, EcsVmError> {
        Ok(match (kind, payload) {
            (0, _) => DmValue::Null,
            (1, _) => frame.source.map(DmValue::Entity).unwrap_or(DmValue::Null),
            (2, _) => frame.return_value.clone(),
            (3, _) => frame.usr.map(DmValue::Entity).unwrap_or(DmValue::Null),
            (4, _) => DmValue::List(frame.args_list.clone()),
            (5, _) => self.dm_world.map(DmValue::Entity).ok_or_else(|| {
                EcsVmError::Unsupported("world reference before singleton allocation".into())
            })?,
            (7, _) => {
                let collection = inputs.get(*cursor).copied().ok_or_else(|| {
                    EcsVmError::Unsupported("native list reference omitted collection".into())
                })?;
                let key = inputs.get(*cursor + 1).copied().ok_or_else(|| {
                    EcsVmError::Unsupported("native list reference omitted key".into())
                })?;
                *cursor += 2;
                let collection =
                    unsafe { self.full_native_runtime_value(frame, slots, tags, collection)? };
                let key = unsafe { self.full_native_runtime_value(frame, slots, tags, key)? };
                self.list_get(&collection, &key)?
            }
            (8, Some(index)) => frame
                .arguments
                .get(index as usize)
                .cloned()
                .ok_or(EcsVmError::InvalidArgument(index as u8))?,
            (9, Some(index)) => {
                let slot = self
                    .native_tier
                    .full_local_slot_index(frame.procedure_id, index as usize)
                    .ok_or(EcsVmError::InvalidLocal(index as u8))?;
                let payload = unsafe { *slots.add(slot) };
                let tag = unsafe { *tags.add(slot) };
                frame
                    .locals
                    .get(index as usize)
                    .cloned()
                    .or_else(|| {
                        rustydream_jit::decode_native_value(payload, tag)
                            .and_then(|value| self.materialize_native_value(value).ok())
                    })
                    .ok_or(EcsVmError::InvalidLocal(index as u8))?
            }
            (10, Some(index)) => self.load_global(index)?,
            (11, Some(index)) => DmValue::Procedure(index),
            (12, Some(name)) => {
                let owner = inputs.get(*cursor).copied().ok_or_else(|| {
                    EcsVmError::Unsupported("native field reference omitted owner".into())
                })?;
                *cursor += 1;
                let DmValue::Entity(entity) =
                    (unsafe { self.full_native_runtime_value(frame, slots, tags, owner)? })
                else {
                    return Err(EcsVmError::ExpectedEntity);
                };
                let name = self.reference_name(Some(name))?;
                if expression_field {
                    self.dereference_expression_field(entity, &name)?
                } else {
                    self.load_field(entity, &name)?
                }
            }
            (13, Some(name)) => {
                let entity = frame.source.ok_or(EcsVmError::ExpectedEntity)?;
                let name = self.reference_name(Some(name))?;
                if expression_field {
                    self.dereference_expression_field(entity, &name)?
                } else {
                    self.load_field(entity, &name)?
                }
            }
            other => {
                return Err(EcsVmError::Unsupported(format!(
                    "native runtime reference {other:?}"
                )));
            }
        })
    }

    fn full_native_dereference_named(
        &mut self,
        owner: DmValue,
        name: &str,
    ) -> Result<DmValue, EcsVmError> {
        Ok(match owner {
            DmValue::Entity(entity) if name == "transform" => {
                self.dereference_expression_field(entity, name)?
            }
            DmValue::Entity(entity) => self.dereference_field(entity, name)?,
            DmValue::Type(type_id) if name == "type" => DmValue::Type(type_id),
            DmValue::Type(type_id) if name == "parent_type" => self
                .runtime
                .parent_type_id(type_id)
                .map(DmValue::Type)
                .unwrap_or(DmValue::Null),
            DmValue::Type(type_id) => self
                .runtime
                .initial_field(type_id, name)
                .unwrap_or(DmValue::Null),
            DmValue::List(list) | DmValue::AssociativeList(list) if name == "len" => {
                DmValue::Number(list.len() as f64)
            }
            DmValue::Procedure(procedure) => self
                .runtime
                .procedure_field(procedure, name)
                .ok_or_else(|| {
                    EcsVmError::Unsupported(format!(
                        "unknown procedure field `{name}` on procedure {procedure}"
                    ))
                })?,
            DmValue::Null => DmValue::Null,
            value => {
                return Err(EcsVmError::Unsupported(format!(
                    "native dereference {name} on {value:?}"
                )));
            }
        })
    }

    unsafe fn full_native_runtime_store_reference(
        &mut self,
        frame: &mut ExecutionFrame,
        slots: *mut f64,
        tags: *mut u8,
        kind: u8,
        payload: Option<u32>,
        inputs: &[ValueId],
        cursor: &mut usize,
        value: DmValue,
    ) -> Result<bool, EcsVmError> {
        match (kind, payload) {
            (2, _) => {
                frame.return_value = value.clone();
                let slot = self
                    .native_tier
                    .full_return_value_slot_index(frame.procedure_id)
                    .ok_or_else(|| {
                        EcsVmError::Unsupported("native return slot is unavailable".into())
                    })?;
                let (payload, tag) =
                    rustydream_jit::encode_native_value(self.full_native_transport_value(&value));
                unsafe {
                    *slots.add(slot) = payload;
                    *tags.add(slot) = tag;
                }
            }
            (3, _) => {
                frame.usr = match value {
                    DmValue::Null => None,
                    DmValue::Entity(entity) => Some(entity),
                    _ => return Err(EcsVmError::ExpectedEntity),
                };
            }
            (7, _) => {
                let collection = inputs.get(*cursor).copied().ok_or_else(|| {
                    EcsVmError::Unsupported("native list store omitted collection".into())
                })?;
                let key = inputs.get(*cursor + 1).copied().ok_or_else(|| {
                    EcsVmError::Unsupported("native list store omitted key".into())
                })?;
                *cursor += 2;
                let collection =
                    unsafe { self.full_native_runtime_value(frame, slots, tags, collection)? };
                let key = unsafe { self.full_native_runtime_value(frame, slots, tags, key)? };
                self.list_set(&collection, key, value)?;
            }
            (8, Some(index)) => {
                let argument = frame
                    .arguments
                    .get_mut(index as usize)
                    .ok_or(EcsVmError::InvalidArgument(index as u8))?;
                *argument = value.clone();
                frame
                    .args_list
                    .set(DmValue::Number(index as f64 + 1.0), value)?;
                frame.observed_args_revision = frame.args_list.revision();
            }
            (9, Some(index)) => {
                let local = frame
                    .locals
                    .get_mut(index as usize)
                    .ok_or(EcsVmError::InvalidLocal(index as u8))?;
                *local = value.clone();
                let slot = self
                    .native_tier
                    .full_local_slot_index(frame.procedure_id, index as usize)
                    .ok_or(EcsVmError::InvalidLocal(index as u8))?;
                let (payload, tag) =
                    rustydream_jit::encode_native_value(self.full_native_transport_value(&value));
                unsafe {
                    *slots.add(slot) = payload;
                    *tags.add(slot) = tag;
                }
            }
            (10, Some(index)) => self.store_global(index, value)?,
            (12, Some(name)) => {
                let owner = inputs.get(*cursor).copied().ok_or_else(|| {
                    EcsVmError::Unsupported("native field store omitted owner".into())
                })?;
                *cursor += 1;
                let owner = unsafe { self.full_native_runtime_value(frame, slots, tags, owner)? };
                let name = self.reference_name(Some(name))?;
                match owner {
                    DmValue::Entity(entity) => self.store_field(entity, &name, value)?,
                    DmValue::List(list) | DmValue::AssociativeList(list) if name == "len" => {
                        let length = match value {
                            DmValue::Number(length)
                                if length.is_finite()
                                    && length >= 0.0
                                    && length <= 16_777_216.0 =>
                            {
                                length as usize
                            }
                            DmValue::Null => 0,
                            _ => return Err(EcsVmError::ExpectedNumber),
                        };
                        list.set_len(length);
                    }
                    _ => return Err(EcsVmError::ExpectedEntity),
                }
            }
            (13, Some(name)) => {
                let entity = frame.source.ok_or(EcsVmError::ExpectedEntity)?;
                let name = self.reference_name(Some(name))?;
                self.store_field(entity, &name, value)?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    unsafe fn service_full_native_runtime_terminator(
        &mut self,
        frame: &mut ExecutionFrame,
        block: u32,
        block_index: usize,
        slots: *mut f64,
        tags: *mut u8,
    ) -> Result<Option<bool>, EcsVmError> {
        let terminator = frame
            .procedure
            .blocks
            .get(block_index)
            .filter(|candidate| candidate.id.0 == block)
            .map(|block| std::ptr::from_ref(&block.terminator))
            .ok_or_else(|| {
                EcsVmError::Unsupported(format!("native runtime terminator block {block}"))
            })?;
        let Terminator::OpenDreamBranch {
            opcode,
            operands,
            inputs,
            fallthrough_arguments,
            target_arguments,
            ..
        } = (unsafe { &*terminator })
        else {
            return Ok(None);
        };
        let target = match *opcode {
            0x43 => {
                let id = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::Enumerator(id) => Some(*id),
                        _ => None,
                    })
                    .ok_or_else(|| EcsVmError::Unsupported("EnumerateAssoc has no id".into()))?;
                let destinations = operands
                    .iter()
                    .filter_map(|operand| match operand {
                        OpenDreamOperand::Reference { kind, payload } => Some((*kind, *payload)),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                if destinations.len() != 2
                    || destinations
                        .iter()
                        .any(|destination| !matches!(destination, (9 | 10, Some(_))))
                {
                    return Ok(None);
                }
                let next = frame.enumerators.get_mut(&id).and_then(|(items, index)| {
                    let value = items.get(*index).cloned();
                    *index += usize::from(value.is_some());
                    value
                });
                let Some(value) = next else {
                    return Ok(Some(true));
                };
                let (key, associated) = match value {
                    DmValue::Tuple(mut pair) if pair.len() == 2 => {
                        let associated = pair.pop().unwrap();
                        (pair.pop().unwrap(), associated)
                    }
                    value => (value, DmValue::Null),
                };
                for ((kind, payload), value) in destinations.into_iter().zip([associated, key]) {
                    match (kind, payload) {
                        (9, Some(index)) => {
                            *frame
                                .locals
                                .get_mut(index as usize)
                                .ok_or(EcsVmError::InvalidLocal(index as u8))? = value.clone();
                            let slot = self
                                .native_tier
                                .full_local_slot_index(frame.procedure_id, index as usize)
                                .ok_or(EcsVmError::InvalidLocal(index as u8))?;
                            let (payload, tag) = rustydream_jit::encode_native_value(
                                self.full_native_transport_value(&value),
                            );
                            unsafe {
                                *slots.add(slot) = payload;
                                *tags.add(slot) = tag;
                            }
                        }
                        (10, Some(index)) => self.store_global(index, value)?,
                        _ => unreachable!("associative enumerator destination was guarded"),
                    }
                }
                false
            }
            0x3b => {
                let id = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::Enumerator(id) => Some(*id),
                        _ => None,
                    })
                    .ok_or_else(|| EcsVmError::Unsupported("Enumerate has no id".into()))?;
                let destination = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::Reference { kind, payload } => Some((*kind, *payload)),
                        _ => None,
                    })
                    .ok_or_else(|| EcsVmError::Unsupported("Enumerate has no output".into()))?;
                if !matches!(destination, (9 | 10, Some(_))) {
                    // The canonical path owns argument/field mutation hooks.
                    // Decline before advancing the enumerator.
                    return Ok(None);
                }
                let next = frame.enumerators.get_mut(&id).and_then(|(items, index)| {
                    let value = items.get(*index).cloned();
                    *index += usize::from(value.is_some());
                    value
                });
                let Some(value) = next else {
                    // OpenDream Enumerate branches to target when exhausted.
                    return Ok(Some(true));
                };
                let value = match value {
                    DmValue::Tuple(pair) => pair.into_iter().next().unwrap_or(DmValue::Null),
                    value => value,
                };
                match destination {
                    (9, Some(index)) => {
                        *frame
                            .locals
                            .get_mut(index as usize)
                            .ok_or(EcsVmError::InvalidLocal(index as u8))? = value.clone();
                        let slot = self
                            .native_tier
                            .full_local_slot_index(frame.procedure_id, index as usize)
                            .ok_or(EcsVmError::InvalidLocal(index as u8))?;
                        let (payload, tag) = rustydream_jit::encode_native_value(
                            self.full_native_transport_value(&value),
                        );
                        unsafe {
                            *slots.add(slot) = payload;
                            *tags.add(slot) = tag;
                        }
                    }
                    (10, Some(index)) => self.store_global(index, value)?,
                    _ => unreachable!("enumerator destination was guarded"),
                }
                // A produced item follows the fallthrough edge.
                false
            }
            0x65 => {
                let tested = target_arguments
                    .last()
                    .or_else(|| fallthrough_arguments.last())
                    .copied()
                    .ok_or_else(|| {
                        EcsVmError::Unsupported(
                            "native JumpIfNullNoPop omitted tested value".into(),
                        )
                    })?;
                matches!(
                    unsafe { self.full_native_runtime_value(frame, slots, tags, tested)? },
                    DmValue::Null
                )
            }
            0x8d => {
                let tested = match inputs.first().copied() {
                    Some(value) => unsafe {
                        self.full_native_runtime_value(frame, slots, tags, value)?
                    },
                    None => DmValue::Null,
                };
                let case = operands.iter().find_map(|operand| match operand {
                    OpenDreamOperand::Float(case) => Some(*case as f64),
                    _ => None,
                });
                case.is_some_and(|case| matches!(tested, DmValue::Number(value) if value == case))
            }
            0x93 => {
                let tested = match inputs.first().copied() {
                    Some(value) => unsafe {
                        self.full_native_runtime_value(frame, slots, tags, value)?
                    },
                    None => DmValue::Null,
                };
                let case = operands.iter().find_map(|operand| match operand {
                    OpenDreamOperand::String(id) => self.module.strings.get(*id as usize),
                    _ => None,
                });
                case.is_some_and(|case| matches!(&tested, DmValue::String(value) if value == case))
            }
            0x32 => {
                let [value, case] = inputs.as_slice() else {
                    return Err(EcsVmError::Unsupported(
                        "native switch case requires two inputs".into(),
                    ));
                };
                let value = unsafe { self.full_native_runtime_value(frame, slots, tags, *value)? };
                let case = unsafe { self.full_native_runtime_value(frame, slots, tags, *case)? };
                binary(BinaryOperation::Equal, value, case)?.truthy()
            }
            0x05 => {
                let [value, lower, upper] = inputs.as_slice() else {
                    return Err(EcsVmError::Unsupported(
                        "native switch range requires three inputs".into(),
                    ));
                };
                let value = unsafe { self.full_native_runtime_value(frame, slots, tags, *value)? };
                let lower = unsafe { self.full_native_runtime_value(frame, slots, tags, *lower)? };
                let upper = unsafe { self.full_native_runtime_value(frame, slots, tags, *upper)? };
                binary(BinaryOperation::GreaterEqual, value.clone(), lower)?.truthy()
                    && binary(BinaryOperation::LessEqual, value, upper)?.truthy()
            }
            0x8b => {
                let (kind, payload) = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::Reference { kind, payload } => Some((*kind, *payload)),
                        _ => None,
                    })
                    .ok_or_else(|| {
                        EcsVmError::Unsupported("native reference branch omitted reference".into())
                    })?;
                let mut cursor = 0;
                let value = unsafe {
                    self.full_native_runtime_reference_value(
                        frame,
                        slots,
                        tags,
                        kind,
                        payload,
                        &inputs,
                        &mut cursor,
                        false,
                    )?
                };
                !value.truthy()
            }
            _ => return Ok(None),
        };
        Ok(Some(target))
    }

    /// Service operations whose semantics are already exposed as narrow VM
    /// intrinsics without returning from the generated procedure. The raw
    /// payload/tag arrays are the authoritative frame for this synchronous
    /// callback; opaque values use the sparse canonical side table only.
    fn poll_full_native_atomic_call(
        &self,
        procedure: u32,
        arguments: &[DmValue],
        fuel: &mut usize,
    ) -> Result<Option<DmValue>, EcsVmError> {
        let native_arguments = arguments
            .iter()
            .map(|value| self.full_native_transport_value(value))
            .collect::<Vec<_>>();
        match self
            .native_tier
            .poll_values(procedure, &native_arguments, fuel)
        {
            rustydream_jit::NativePoll::Complete(value) => {
                Ok(Some(self.materialize_native_value(value)?))
            }
            rustydream_jit::NativePoll::Yielded(_)
            | rustydream_jit::NativePoll::Deoptimized(_)
            | rustydream_jit::NativePoll::HostRequest(_)
            | rustydream_jit::NativePoll::CompleteImplicitReturn
            | rustydream_jit::NativePoll::NotCompiled => Ok(None),
        }
    }

    unsafe fn service_full_native_runtime_instruction<const HELPER: usize>(
        &mut self,
        frame: &mut ExecutionFrame,
        block: u32,
        block_index: usize,
        instruction: usize,
        slots: *mut f64,
        tags: *mut u8,
        dirty: *mut u8,
        fuel: *mut usize,
        yielded: &mut bool,
    ) -> Result<bool, EcsVmError> {
        let operation = frame
            .procedure
            .blocks
            .get(block_index)
            .filter(|candidate| candidate.id.0 == block)
            .and_then(|candidate| candidate.instructions.get(instruction))
            .map(|instruction| std::ptr::from_ref(&instruction.operation))
            .ok_or_else(|| {
                EcsVmError::Unsupported(format!(
                    "native runtime intrinsic position ({block}, {instruction})"
                ))
            })?;
        let completed = match unsafe { &*operation } {
            Operation::Load {
                place: Place::Local(index),
            } if HELPER == rustydream_jit::NATIVE_HELPER_LOAD_LOCAL => {
                let index = *index;
                Some(
                    frame
                        .locals
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidLocal(index))?,
                )
            }
            Operation::Store {
                place: Place::Local(index),
                value,
            } if HELPER == rustydream_jit::NATIVE_HELPER_STORE_LOCAL => {
                let (index, value) = (*index, *value);
                let value = unsafe { self.full_native_runtime_value(frame, slots, tags, value)? };
                let local = frame
                    .locals
                    .get_mut(index as usize)
                    .ok_or(EcsVmError::InvalidLocal(index))?;
                *local = value.clone();
                let slot = self
                    .native_tier
                    .full_local_slot_index(frame.procedure_id, index as usize)
                    .ok_or(EcsVmError::InvalidLocal(index))?;
                let (payload, tag) =
                    rustydream_jit::encode_native_value(self.full_native_transport_value(&value));
                unsafe {
                    *slots.add(slot) = payload;
                    *tags.add(slot) = tag;
                }
                None
            }
            Operation::Load {
                place: Place::Global(index),
            } if HELPER == rustydream_jit::NATIVE_HELPER_LOAD_GLOBAL => {
                Some(self.load_global(*index)?)
            }
            Operation::Load {
                place: Place::Index { collection, key },
            } if HELPER == rustydream_jit::NATIVE_HELPER_LOAD_INDEX => {
                let collection =
                    unsafe { self.full_native_runtime_value(frame, slots, tags, *collection)? };
                let key = unsafe { self.full_native_runtime_value(frame, slots, tags, *key)? };
                Some(self.list_get(&collection, &key)?)
            }
            Operation::Load {
                place: Place::Field { object, name },
            } if HELPER == rustydream_jit::NATIVE_HELPER_LOAD_FIELD => {
                let DmValue::Entity(entity) =
                    (unsafe { self.full_native_runtime_value(frame, slots, tags, *object)? })
                else {
                    return Err(EcsVmError::ExpectedEntity);
                };
                let name = self
                    .module
                    .strings
                    .get(*name as usize)
                    .cloned()
                    .ok_or_else(|| EcsVmError::UnknownField(format!("string#{name}")))?;
                Some(self.load_field(entity, &name)?)
            }
            Operation::Store {
                place: Place::Global(index),
                value,
            } if HELPER == rustydream_jit::NATIVE_HELPER_STORE_GLOBAL => {
                let value = unsafe { self.full_native_runtime_value(frame, slots, tags, *value)? };
                self.store_global(*index, value)?;
                None
            }
            Operation::Store {
                place: Place::Index { collection, key },
                value,
            } if HELPER == rustydream_jit::NATIVE_HELPER_STORE_INDEX => {
                let collection =
                    unsafe { self.full_native_runtime_value(frame, slots, tags, *collection)? };
                let key = unsafe { self.full_native_runtime_value(frame, slots, tags, *key)? };
                let value = unsafe { self.full_native_runtime_value(frame, slots, tags, *value)? };
                self.list_set(&collection, key, value)?;
                None
            }
            Operation::Store {
                place: Place::Field { object, name },
                value,
            } if HELPER == rustydream_jit::NATIVE_HELPER_STORE_FIELD => {
                let DmValue::Entity(entity) =
                    (unsafe { self.full_native_runtime_value(frame, slots, tags, *object)? })
                else {
                    return Err(EcsVmError::ExpectedEntity);
                };
                let value = unsafe { self.full_native_runtime_value(frame, slots, tags, *value)? };
                let name = self
                    .module
                    .strings
                    .get(*name as usize)
                    .cloned()
                    .ok_or_else(|| EcsVmError::UnknownField(format!("string#{name}")))?;
                self.store_field(entity, &name, value)?;
                None
            }
            Operation::Binary {
                operation,
                lhs,
                rhs,
            } if HELPER == rustydream_jit::NATIVE_HELPER_BINARY => {
                let lhs = unsafe { self.full_native_runtime_value(frame, slots, tags, *lhs)? };
                let rhs = unsafe { self.full_native_runtime_value(frame, slots, tags, *rhs)? };
                Some(binary(*operation, lhs, rhs)?)
            }
            Operation::Unary { operation, value }
                if HELPER == rustydream_jit::NATIVE_HELPER_UNARY =>
            {
                let value = unsafe { self.full_native_runtime_value(frame, slots, tags, *value)? };
                Some(unary(self.runtime.as_ref(), *operation, value)?)
            }
            Operation::CreateList { values }
                if HELPER == rustydream_jit::NATIVE_HELPER_CREATE_LIST =>
            {
                Some(DmValue::list(
                    values
                        .iter()
                        .copied()
                        .map(|value| unsafe {
                            self.full_native_runtime_value(frame, slots, tags, value)
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                ))
            }
            Operation::TupleElement { tuple, index }
                if HELPER == rustydream_jit::NATIVE_HELPER_TUPLE_ELEMENT =>
            {
                let DmValue::Tuple(values) =
                    (unsafe { self.full_native_runtime_value(frame, slots, tags, *tuple)? })
                else {
                    return Err(EcsVmError::Unsupported(
                        "native tuple projection requires tuple input".into(),
                    ));
                };
                Some(values.get(*index as usize).cloned().ok_or(
                    EcsVmError::InvalidTupleElement {
                        index: *index,
                        length: values.len(),
                    },
                )?)
            }
            Operation::FormatString { template, values }
                if HELPER == rustydream_jit::NATIVE_HELPER_FORMAT_STRING =>
            {
                let template = self.module.strings.get(*template as usize).ok_or_else(|| {
                    EcsVmError::Unsupported(format!("invalid format string {template}"))
                })?;
                let values = values
                    .iter()
                    .copied()
                    .map(|value| unsafe {
                        self.full_native_runtime_value(frame, slots, tags, value)
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Some(DmValue::String(format_dm_string(
                    template,
                    &values,
                    |value| self.stringify(value),
                    |value| self.reference_string(value),
                )?))
            }
            Operation::Constant { value } if HELPER == rustydream_jit::NATIVE_HELPER_CONSTANT => {
                Some(match value {
                    ConstantValue::Null => DmValue::Null,
                    ConstantValue::Number(value) => DmValue::Number(*value as f64),
                    ConstantValue::String(id) => DmValue::String(
                        self.module
                            .strings
                            .get(*id as usize)
                            .cloned()
                            .unwrap_or_default(),
                    ),
                    ConstantValue::Type(id) => DmValue::Type(*id),
                    ConstantValue::Procedure(id) => DmValue::Procedure(*id),
                    ConstantValue::Resource(id) => self.resource_value(*id),
                })
            }
            Operation::Discard { .. } if HELPER == rustydream_jit::NATIVE_HELPER_DISCARD => None,
            Operation::OpenDream {
                opcode: 0x06,
                operands,
                inputs,
                output_count,
            } if HELPER == rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x06 => {
                let (kind, payload) = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::Reference { kind, payload } => Some((*kind, *payload)),
                        _ => None,
                    })
                    .ok_or_else(|| {
                        EcsVmError::Unsupported(
                            "native runtime PushReferenceValue has no reference".into(),
                        )
                    })?;
                let mut cursor = 0;
                let value = unsafe {
                    self.full_native_runtime_reference_value(
                        frame,
                        slots,
                        tags,
                        kind,
                        payload,
                        &inputs,
                        &mut cursor,
                        true,
                    )?
                };
                normalize_opendream_result(Some(value), *output_count)?
            }
            Operation::OpenDream {
                opcode: 0x87,
                operands,
                inputs,
                output_count,
            } if HELPER == rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x87 => {
                let mut cursor = 0;
                let mut values = Vec::with_capacity(*output_count as usize);
                for operand in operands {
                    let OpenDreamOperand::Reference { kind, payload } = operand else {
                        continue;
                    };
                    values.push(unsafe {
                        self.full_native_runtime_reference_value(
                            frame,
                            slots,
                            tags,
                            *kind,
                            *payload,
                            &inputs,
                            &mut cursor,
                            false,
                        )?
                    });
                }
                normalize_opendream_result(Some(DmValue::Tuple(values)), *output_count)?
            }
            Operation::OpenDream {
                opcode: 0x69,
                inputs,
                output_count,
                ..
            } if HELPER == rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x69 => {
                let owner = match inputs.first().copied() {
                    Some(value) => unsafe {
                        self.full_native_runtime_value(frame, slots, tags, value)?
                    },
                    None => DmValue::Null,
                };
                let key = match inputs.get(1).copied() {
                    Some(value) => unsafe {
                        self.full_native_runtime_value(frame, slots, tags, value)?
                    },
                    None => DmValue::Null,
                };
                let value = match owner {
                    DmValue::List(list) | DmValue::AssociativeList(list) => list.get(&key),
                    DmValue::String(text) | DmValue::TypePath(text) => {
                        let index = match key {
                            DmValue::Number(value)
                                if value.is_finite() && value.fract() == 0.0 && value >= 1.0 =>
                            {
                                value as usize
                            }
                            _ => 0,
                        };
                        if index == 0 {
                            DmValue::Null
                        } else {
                            text.chars()
                                .nth(index - 1)
                                .map(|character| DmValue::String(character.to_string()))
                                .unwrap_or(DmValue::Null)
                        }
                    }
                    DmValue::Null => DmValue::Null,
                    other => {
                        return Err(EcsVmError::Unsupported(format!(
                            "native runtime DereferenceIndex on {other:?}"
                        )));
                    }
                };
                normalize_opendream_result(Some(value), *output_count)?
            }
            Operation::OpenDream {
                opcode: opcode @ (0x01 | 0x24 | 0x2a | 0x2b | 0x40 | 0x42 | 0x81),
                inputs,
                output_count,
                ..
            } if HELPER == rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + usize::from(*opcode) => {
                let items = inputs
                    .iter()
                    .map(|value| unsafe {
                        self.full_native_runtime_value(frame, slots, tags, *value)
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                if *opcode == 0x24
                    && let Some(DmValue::List(list) | DmValue::AssociativeList(list)) =
                        items.first()
                {
                    let accepted = |value: &DmValue| match items.get(1) {
                        Some(DmValue::List(rhs) | DmValue::AssociativeList(rhs)) => {
                            rhs.values().contains(value)
                        }
                        Some(rhs) => rhs == value,
                        None => false,
                    };
                    let values: Vec<_> = list.values().into_iter().filter(accepted).collect();
                    let result = DmList::new(values.clone());
                    let associations = list.association_entries();
                    for value in values {
                        if let Some((_, associated)) =
                            associations.iter().find(|(key, _)| key == &value)
                            && !matches!(associated, DmValue::Null)
                        {
                            result.set(value, associated.clone())?;
                        }
                    }
                    normalize_opendream_result(Some(DmValue::List(result)), *output_count)?
                } else if *opcode == 0x2b
                    && let (Some(DmValue::List(lhs) | DmValue::AssociativeList(lhs)), Some(rhs)) =
                        (items.first(), items.get(1))
                {
                    let result = lhs.shallow_copy();
                    result.combine(rhs)?;
                    let value = if result.association_entries().is_empty() {
                        DmValue::List(result)
                    } else {
                        DmValue::AssociativeList(result)
                    };
                    normalize_opendream_result(Some(value), *output_count)?
                } else {
                    let number = |index: usize| -> Result<f64, EcsVmError> {
                        let value = items.get(index).cloned().unwrap_or(DmValue::Null);
                        match value {
                            DmValue::Number(value) => Ok(value),
                            DmValue::Null => Ok(0.0),
                            _ => Err(EcsVmError::ExpectedNumber),
                        }
                    };
                    let lhs = number(0)?;
                    let rhs = number(1)?;
                    let value = DmValue::Number(match opcode {
                        0x01 => ((lhs as i32) << ((rhs as u32) & 31)) as f64,
                        0x24 => ((lhs as i32) & (rhs as i32)) as f64,
                        0x2a => ((lhs as i32) ^ (rhs as i32)) as f64,
                        0x2b => ((lhs as i32) | (rhs as i32)) as f64,
                        0x40 => ((lhs as i32) >> ((rhs as u32) & 31)) as f64,
                        0x42 => (lhs as f32).powf(rhs as f32) as f64,
                        0x81 => (lhs as f32).log(rhs as f32) as f64,
                        _ => unreachable!(),
                    });
                    normalize_opendream_result(Some(value), *output_count)?
                }
            }
            Operation::OpenDream {
                opcode: 0x2c,
                inputs,
                output_count,
                ..
            } if HELPER == rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x2c => {
                let value = match inputs.first().copied() {
                    Some(value) => unsafe {
                        self.full_native_runtime_value(frame, slots, tags, value)?
                    },
                    None => DmValue::Null,
                };
                let value = match value {
                    DmValue::Number(value) => value as i32,
                    DmValue::Null => 0,
                    _ => return Err(EcsVmError::ExpectedNumber),
                };
                normalize_opendream_result(Some(DmValue::Number((!value) as f64)), *output_count)?
            }
            Operation::OpenDream {
                opcode: 0x47,
                inputs,
                output_count,
                ..
            } if HELPER == rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x47 => {
                let packed = |value: ValueId| unsafe {
                    rustydream_jit::decode_native_value(
                        *slots.add(value.0 as usize),
                        *tags.add(value.0 as usize),
                    )
                };
                let packed_owner = inputs.first().copied().and_then(packed);
                let packed_name = inputs.get(1).copied().and_then(packed);
                let direct_type = match packed_owner {
                    Some(rustydream_jit::NativeValue::Type(type_id)) => Some(type_id),
                    Some(rustydream_jit::NativeValue::Entity(bits)) => {
                        Some(runtime::entity_type(&self.world, Entity::from_bits(bits))?)
                    }
                    Some(rustydream_jit::NativeValue::Null) | None => frame
                        .source
                        .map(|entity| runtime::entity_type(&self.world, entity))
                        .transpose()?,
                    _ => None,
                };
                if let (Some(type_id), Some(rustydream_jit::NativeValue::String(name_id))) =
                    (direct_type, packed_name)
                {
                    if let Some(value) = self
                        .native_initial_field_cache
                        .borrow()
                        .get(&(type_id, name_id))
                        .cloned()
                    {
                        normalize_opendream_result(Some(value), *output_count)?
                    } else {
                        let name = self.module.strings.get(name_id as usize).ok_or_else(|| {
                            EcsVmError::UnknownField(format!("initial() string id {name_id}"))
                        })?;
                        let value = self
                            .runtime
                            .initial_field(type_id, name)
                            .unwrap_or(DmValue::Null);
                        self.native_initial_field_cache
                            .borrow_mut()
                            .insert((type_id, name_id), value.clone());
                        normalize_opendream_result(Some(value), *output_count)?
                    }
                } else {
                    let owner = match inputs.first().copied() {
                        Some(value) => unsafe {
                            self.full_native_runtime_value(frame, slots, tags, value)?
                        },
                        None => DmValue::Null,
                    };
                    let name = match inputs.get(1).copied() {
                        Some(value) => unsafe {
                            self.full_native_runtime_value(frame, slots, tags, value)?
                        },
                        None => DmValue::Null,
                    };
                    let DmValue::String(name) = name else {
                        return Err(EcsVmError::UnknownField("initial() field name".into()));
                    };
                    let type_id = match owner {
                        DmValue::Type(type_id) => type_id,
                        DmValue::Entity(entity) => runtime::entity_type(&self.world, entity)?,
                        DmValue::Null => frame
                            .source
                            .map(|entity| runtime::entity_type(&self.world, entity))
                            .transpose()?
                            .ok_or(EcsVmError::ExpectedEntity)?,
                        other => {
                            return Err(EcsVmError::Unsupported(format!(
                                "initial({other:?}.{name}) requires an object or type path"
                            )));
                        }
                    };
                    let value = self
                        .runtime
                        .initial_field(type_id, &name)
                        .unwrap_or(DmValue::Null);
                    normalize_opendream_result(Some(value), *output_count)?
                }
            }
            Operation::OpenDream {
                opcode: opcode @ (0x48 | 0x49),
                inputs,
                output_count,
                ..
            } if HELPER == rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + usize::from(*opcode) => {
                let value = match inputs.first().copied() {
                    Some(value) => unsafe {
                        self.full_native_runtime_value(frame, slots, tags, value)?
                    },
                    None => DmValue::Null,
                };
                let expected = match inputs.get(1).copied() {
                    Some(value) => unsafe {
                        self.full_native_runtime_value(frame, slots, tags, value)?
                    },
                    None => DmValue::Null,
                };
                let expected = match expected {
                    DmValue::Type(type_id) => Some(type_id),
                    DmValue::Entity(entity) => Some(runtime::entity_type(&self.world, entity)?),
                    _ => None,
                };
                let matches = expected
                    .map(|expected| self.value_is_subtype(&value, expected))
                    .transpose()?
                    .unwrap_or(false);
                let result = if *opcode == 0x48 {
                    if matches { value } else { DmValue::Null }
                } else {
                    DmValue::Number(matches as u8 as f64)
                };
                normalize_opendream_result(Some(result), *output_count)?
            }
            Operation::OpenDream {
                opcode: 0x54,
                inputs,
                output_count,
                ..
            } if HELPER == rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x54 => {
                self.random_state = self.random_state.wrapping_add(0x9e37_79b9_7f4a_7c15);
                let mut random = self.random_state;
                random = (random ^ (random >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
                random = (random ^ (random >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
                random ^= random >> 31;
                let value = if inputs.len() == 1 {
                    let choice =
                        unsafe { self.full_native_runtime_value(frame, slots, tags, inputs[0])? };
                    match choice {
                        DmValue::List(list) | DmValue::AssociativeList(list) => {
                            let length = list.len();
                            if length == 0 {
                                return Err(EcsVmError::Unsupported(
                                    "pick() from empty list".into(),
                                ));
                            }
                            list.get(&DmValue::Number(((random as usize) % length + 1) as f64))
                        }
                        choice => choice,
                    }
                } else {
                    if inputs.is_empty() {
                        return Err(EcsVmError::Unsupported("pick() from no choices".into()));
                    }
                    unsafe {
                        self.full_native_runtime_value(
                            frame,
                            slots,
                            tags,
                            inputs[(random as usize) % inputs.len()],
                        )?
                    }
                };
                normalize_opendream_result(Some(value), *output_count)?
            }
            Operation::OpenDream {
                opcode: 0x95,
                operands,
                inputs,
                output_count,
            } if HELPER == rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x95 => {
                let expected = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::Type(id) => Some(*id),
                        _ => None,
                    })
                    .ok_or_else(|| {
                        EcsVmError::Unsupported("native runtime IsTypeDirect has no type".into())
                    })?;
                let value = match inputs.first().copied() {
                    Some(value) => unsafe {
                        self.full_native_runtime_value(frame, slots, tags, value)?
                    },
                    None => DmValue::Null,
                };
                let matches = self.value_is_subtype(&value, expected)?;
                normalize_opendream_result(
                    Some(DmValue::Number(matches as u8 as f64)),
                    *output_count,
                )?
            }
            Operation::OpenDream {
                opcode: 0x86,
                operands,
                inputs,
                output_count,
            } if HELPER == rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x86 => {
                let (kind, payload) = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::Reference { kind, payload } => Some((*kind, *payload)),
                        _ => None,
                    })
                    .ok_or_else(|| {
                        EcsVmError::Unsupported("native runtime dereference has no owner".into())
                    })?;
                let mut cursor = 0;
                let owner = unsafe {
                    self.full_native_runtime_reference_value(
                        frame,
                        slots,
                        tags,
                        kind,
                        payload,
                        &inputs,
                        &mut cursor,
                        false,
                    )?
                };
                let name = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::String(id) => {
                            self.module.strings.get(*id as usize).map(String::as_str)
                        }
                        _ => None,
                    })
                    .ok_or_else(|| {
                        EcsVmError::UnknownField("native runtime dereference string".into())
                    })?;
                // The MIR module is immutable after VM construction; retain a
                // borrowed field name across the mutable semantic helper.
                let name = name as *const str;
                let value = self.full_native_dereference_named(owner, unsafe { &*name })?;
                normalize_opendream_result(Some(value), *output_count)?
            }
            Operation::OpenDream {
                opcode: 0x97,
                operands,
                inputs,
                output_count,
            } if HELPER == rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x97 => {
                let (kind, payload) = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::Reference { kind, payload } => Some((*kind, *payload)),
                        _ => None,
                    })
                    .ok_or_else(|| {
                        EcsVmError::Unsupported(
                            "native runtime ReturnReferenceValue has no reference".into(),
                        )
                    })?;
                let mut cursor = 0;
                let value = unsafe {
                    self.full_native_runtime_reference_value(
                        frame,
                        slots,
                        tags,
                        kind,
                        payload,
                        &inputs,
                        &mut cursor,
                        false,
                    )?
                };
                normalize_opendream_result(Some(value), *output_count)?
            }
            Operation::OpenDream {
                opcode: opcode @ (0x09 | 0x85),
                operands,
                inputs,
                output_count,
            } if HELPER == rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + usize::from(*opcode) => {
                let (kind, payload) = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::Reference { kind, payload } => Some((*kind, *payload)),
                        _ => None,
                    })
                    .ok_or_else(|| {
                        EcsVmError::Unsupported("native runtime Assign has no reference".into())
                    })?;
                if kind == 8 {
                    return Ok(false);
                }
                let value = match inputs.last().copied() {
                    Some(value) => unsafe {
                        self.full_native_runtime_value(frame, slots, tags, value)?
                    },
                    None => DmValue::Null,
                };
                let mut cursor = 0;
                if !unsafe {
                    self.full_native_runtime_store_reference(
                        frame,
                        slots,
                        tags,
                        kind,
                        payload,
                        &inputs,
                        &mut cursor,
                        value.clone(),
                    )?
                } {
                    return Ok(false);
                }
                normalize_opendream_result((*opcode == 0x09).then_some(value), *output_count)?
            }
            Operation::OpenDream {
                opcode: 0x96,
                operands,
                inputs,
                output_count,
            } if HELPER == rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x96 => {
                let (kind, payload) = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::Reference { kind, payload } => Some((*kind, *payload)),
                        _ => None,
                    })
                    .ok_or_else(|| {
                        EcsVmError::Unsupported("native runtime NullRef has no reference".into())
                    })?;
                if kind == 8 {
                    return Ok(false);
                }
                let mut cursor = 0;
                if !unsafe {
                    self.full_native_runtime_store_reference(
                        frame,
                        slots,
                        tags,
                        kind,
                        payload,
                        &inputs,
                        &mut cursor,
                        DmValue::Null,
                    )?
                } {
                    return Ok(false);
                }
                normalize_opendream_result(None, *output_count)?
            }
            Operation::OpenDream {
                opcode: 0x9a | 0x9b,
                operands,
                inputs,
                output_count,
            } if HELPER == rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x9a
                || HELPER == rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x9b =>
            {
                if operands
                    .iter()
                    .any(|operand| matches!(operand, OpenDreamOperand::Reference { kind: 8, .. }))
                {
                    return Ok(false);
                }
                let mut pending = None;
                let mut cursor = 0;
                for operand in operands {
                    match operand {
                        OpenDreamOperand::Float(value) => {
                            pending = Some(DmValue::Number(*value as f64));
                        }
                        OpenDreamOperand::Reference { kind, payload } => {
                            let value = pending.take().ok_or_else(|| {
                                EcsVmError::Unsupported(
                                    "native runtime float assignment omitted value".into(),
                                )
                            })?;
                            if !unsafe {
                                self.full_native_runtime_store_reference(
                                    frame,
                                    slots,
                                    tags,
                                    *kind,
                                    *payload,
                                    &inputs,
                                    &mut cursor,
                                    value,
                                )?
                            } {
                                return Ok(false);
                            }
                        }
                        _ => {}
                    }
                }
                normalize_opendream_result(None, *output_count)?
            }
            Operation::OpenDream {
                opcode: 0x3c,
                operands,
                output_count: 0,
                ..
            } if HELPER == rustydream_jit::NATIVE_HELPER_OPEN_DREAM_BASE + 0x3c => {
                if let Some(id) = operands.iter().find_map(|operand| match operand {
                    OpenDreamOperand::Enumerator(id) => Some(*id),
                    _ => None,
                }) {
                    frame.enumerators.remove(&id);
                }
                None
            }
            Operation::Call {
                target: CallTarget::ParentCurrent,
                arguments,
            } if HELPER == rustydream_jit::NATIVE_HELPER_CALL => {
                let source = frame.source.ok_or(EcsVmError::ExpectedEntity)?;
                let type_id = runtime::entity_type(&self.world, source)?;
                let name = frame.procedure.name.as_str();
                let resolved = if name == "<init>" {
                    self.runtime
                        .resolve_parent_initializer(type_id, frame.procedure_id)
                } else {
                    self.runtime
                        .resolve_parent_proc(type_id, frame.procedure_id, name)
                };
                let Some(procedure) = resolved else {
                    let result = frame.procedure.blocks[block_index]
                        .instructions
                        .get(instruction)
                        .and_then(|instruction| instruction.result)
                        .ok_or_else(|| {
                            EcsVmError::Unsupported(
                                "parent-current call omitted its result slot".into(),
                            )
                        })?;
                    let (payload, tag) =
                        rustydream_jit::encode_native_value(rustydream_jit::NativeValue::Null);
                    unsafe {
                        *slots.add(result.0 as usize) = payload;
                        *tags.add(result.0 as usize) = tag;
                    }
                    frame.values.insert(result, DmValue::Null);
                    frame
                        .full_native_canonical_spills
                        .insert(result, DmValue::Null);
                    return Ok(true);
                };
                if !self.native_tier.full_call_can_run_synchronously(procedure)
                    || native::is_native_stub(self.procedure(procedure)?)
                {
                    return Ok(false);
                }
                if self.profile_interval.is_some() {
                    *self
                        .native_host_requests
                        .entry(format!("native-inline-call:parent:{procedure}"))
                        .or_default() += 1;
                }
                let arguments = match arguments {
                    CallArguments::None => Vec::new(),
                    CallArguments::Positional(values) => values
                        .iter()
                        .copied()
                        .map(|value| unsafe {
                            self.full_native_runtime_value(frame, slots, tags, value)
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                    CallArguments::ForwardCurrent => frame.args_list.values(),
                    CallArguments::ArgList(value) => {
                        let value =
                            unsafe { self.full_native_runtime_value(frame, slots, tags, *value)? };
                        arg_list_values(&value)?
                    }
                    CallArguments::Keyed(_) => return Ok(false),
                };
                if self.native_tier.full_atomic_call_available(procedure) {
                    let Some(value) =
                        self.poll_full_native_atomic_call(procedure, &arguments, unsafe {
                            &mut *fuel
                        })?
                    else {
                        return Ok(false);
                    };
                    Some(value)
                } else {
                    let mut inline_frames = std::mem::take(&mut frame.full_native_inline_frames);
                    if inline_frames.is_empty() {
                        let call = PendingCall {
                            procedure,
                            arguments,
                            source: Some(source),
                            continuation: CallContinuation::Value { output_count: None },
                        };
                        let mut child = self.frame_for_call(call, None)?;
                        child.usr = frame.usr;
                        inline_frames.push(child);
                    }
                    match self.execute_frames_inner(
                        &mut inline_frames,
                        unsafe { &mut *fuel },
                        true,
                    )? {
                        FrameRun::Complete(value) => Some(value),
                        FrameRun::Yielded => {
                            frame.full_native_inline_frames = inline_frames;
                            *yielded = true;
                            return Ok(false);
                        }
                        FrameRun::Sleeping(_) => {
                            return Err(EcsVmError::Unsupported(format!(
                                "analysis marked parent procedure {procedure} non-suspending but it slept"
                            )));
                        }
                        FrameRun::WaitingForPrompt { .. } => {
                            return Err(EcsVmError::Unsupported(format!(
                                "analysis marked parent procedure {procedure} non-suspending but it prompted"
                            )));
                        }
                    }
                }
            }
            Operation::Call {
                target: CallTarget::Virtual { receiver, name },
                arguments,
            } if HELPER == rustydream_jit::NATIVE_HELPER_CALL => {
                let receiver =
                    unsafe { self.full_native_runtime_value(frame, slots, tags, *receiver)? };
                let DmValue::Entity(receiver) = receiver else {
                    return Ok(false);
                };
                // Native regex entities have host-implemented methods that
                // intentionally precede ordinary datum virtual dispatch.
                if self.world.get::<native::NativeRegex>(receiver).is_some() {
                    return Ok(false);
                }
                let name = self
                    .module
                    .strings
                    .get(*name as usize)
                    .cloned()
                    .unwrap_or_default();
                let type_id = runtime::entity_type(&self.world, receiver)?;
                let Some(procedure) = self.resolve_proc_inline_cached(type_id, &name, 0) else {
                    return Ok(false);
                };
                if !self.native_tier.full_call_can_run_synchronously(procedure)
                    || native::is_native_stub(self.procedure(procedure)?)
                {
                    return Ok(false);
                }
                if self.profile_interval.is_some() {
                    *self
                        .native_host_requests
                        .entry(format!("native-inline-call:virtual:{procedure}:{name}"))
                        .or_default() += 1;
                }
                let arguments = match arguments {
                    CallArguments::None => Vec::new(),
                    CallArguments::Positional(values) => values
                        .iter()
                        .copied()
                        .map(|value| unsafe {
                            self.full_native_runtime_value(frame, slots, tags, value)
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                    CallArguments::ForwardCurrent => frame.args_list.values(),
                    CallArguments::ArgList(value) => {
                        let value =
                            unsafe { self.full_native_runtime_value(frame, slots, tags, *value)? };
                        arg_list_values(&value)?
                    }
                    CallArguments::Keyed(_) => return Ok(false),
                };
                if self.native_tier.full_atomic_call_available(procedure) {
                    let Some(value) =
                        self.poll_full_native_atomic_call(procedure, &arguments, unsafe {
                            &mut *fuel
                        })?
                    else {
                        return Ok(false);
                    };
                    Some(value)
                } else {
                    let mut inline_frames = std::mem::take(&mut frame.full_native_inline_frames);
                    if inline_frames.is_empty() {
                        let call = PendingCall {
                            procedure,
                            arguments,
                            source: Some(receiver),
                            continuation: CallContinuation::Value { output_count: None },
                        };
                        let mut child = self.frame_for_call(call, None)?;
                        child.usr = frame.usr;
                        inline_frames.push(child);
                    }
                    match self.execute_frames_inner(
                        &mut inline_frames,
                        unsafe { &mut *fuel },
                        true,
                    )? {
                        FrameRun::Complete(value) => Some(value),
                        FrameRun::Yielded => {
                            frame.full_native_inline_frames = inline_frames;
                            *yielded = true;
                            return Ok(false);
                        }
                        FrameRun::Sleeping(_) => {
                            return Err(EcsVmError::Unsupported(format!(
                                "analysis marked virtual procedure {procedure} non-suspending but it slept"
                            )));
                        }
                        FrameRun::WaitingForPrompt { .. } => {
                            return Err(EcsVmError::Unsupported(format!(
                                "analysis marked virtual procedure {procedure} non-suspending but it prompted"
                            )));
                        }
                    }
                }
            }
            Operation::Call {
                target: CallTarget::StatementPair { source, procedure },
                arguments,
            } if HELPER == rustydream_jit::NATIVE_HELPER_CALL => {
                let source =
                    unsafe { self.full_native_runtime_value(frame, slots, tags, *source)? };
                let DmValue::Entity(source) = source else {
                    return Ok(false);
                };
                let procedure_value =
                    unsafe { self.full_native_runtime_value(frame, slots, tags, *procedure)? };
                let procedure = match procedure_value {
                    DmValue::Procedure(procedure) => procedure,
                    DmValue::String(name) => {
                        let type_id = runtime::entity_type(&self.world, source)?;
                        let Some(procedure) = self.resolve_proc_inline_cached(type_id, &name, 0)
                        else {
                            return Ok(false);
                        };
                        procedure
                    }
                    _ => return Ok(false),
                };
                if !self.native_tier.full_call_can_run_synchronously(procedure)
                    || native::is_native_stub(self.procedure(procedure)?)
                {
                    return Ok(false);
                }
                if self.profile_interval.is_some() {
                    *self
                        .native_host_requests
                        .entry(format!("native-inline-call:dynamic:{procedure}"))
                        .or_default() += 1;
                }
                let arguments = match arguments {
                    CallArguments::None => Vec::new(),
                    CallArguments::Positional(values) => values
                        .iter()
                        .copied()
                        .map(|value| unsafe {
                            self.full_native_runtime_value(frame, slots, tags, value)
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                    CallArguments::ForwardCurrent => frame.args_list.values(),
                    CallArguments::ArgList(value) => {
                        let value =
                            unsafe { self.full_native_runtime_value(frame, slots, tags, *value)? };
                        arg_list_values(&value)?
                    }
                    CallArguments::Keyed(_) => return Ok(false),
                };
                if self.native_tier.full_atomic_call_available(procedure) {
                    let Some(value) =
                        self.poll_full_native_atomic_call(procedure, &arguments, unsafe {
                            &mut *fuel
                        })?
                    else {
                        return Ok(false);
                    };
                    Some(value)
                } else {
                    let mut inline_frames = std::mem::take(&mut frame.full_native_inline_frames);
                    if inline_frames.is_empty() {
                        let call = PendingCall {
                            procedure,
                            arguments,
                            source: Some(source),
                            continuation: CallContinuation::Value { output_count: None },
                        };
                        let mut child = self.frame_for_call(call, None)?;
                        child.usr = frame.usr;
                        inline_frames.push(child);
                    }
                    match self.execute_frames_inner(
                        &mut inline_frames,
                        unsafe { &mut *fuel },
                        true,
                    )? {
                        FrameRun::Complete(value) => Some(value),
                        FrameRun::Yielded => {
                            frame.full_native_inline_frames = inline_frames;
                            *yielded = true;
                            return Ok(false);
                        }
                        FrameRun::Sleeping(_) => {
                            return Err(EcsVmError::Unsupported(format!(
                                "analysis marked dynamic procedure {procedure} non-suspending but it slept"
                            )));
                        }
                        FrameRun::WaitingForPrompt { .. } => {
                            return Err(EcsVmError::Unsupported(format!(
                                "analysis marked dynamic procedure {procedure} non-suspending but it prompted"
                            )));
                        }
                    }
                }
            }
            Operation::Call {
                target: CallTarget::Global(procedure),
                arguments,
            } if HELPER == rustydream_jit::NATIVE_HELPER_CALL
                && self.native_tier.full_atomic_call_available(*procedure) =>
            {
                let arguments = match arguments {
                    CallArguments::None => Vec::new(),
                    CallArguments::Positional(values) => values
                        .iter()
                        .copied()
                        .map(|value| unsafe {
                            self.full_native_runtime_value(frame, slots, tags, value)
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                    CallArguments::ForwardCurrent => frame.args_list.values(),
                    CallArguments::ArgList(value) => {
                        let value =
                            unsafe { self.full_native_runtime_value(frame, slots, tags, *value)? };
                        arg_list_values(&value)?
                    }
                    CallArguments::Keyed(_) => return Ok(false),
                };
                let native_arguments = arguments
                    .iter()
                    .map(|value| self.full_native_transport_value(value))
                    .collect::<Vec<_>>();
                let poll = self
                    .native_tier
                    .poll_values(*procedure, &native_arguments, unsafe { &mut *fuel });
                match poll {
                    rustydream_jit::NativePoll::Complete(value) => {
                        Some(self.materialize_native_value(value)?)
                    }
                    _ => return Ok(false),
                }
            }
            Operation::Call {
                target: CallTarget::Global(procedure),
                arguments,
            } if HELPER == rustydream_jit::NATIVE_HELPER_CALL
                && self.native_tier.full_call_can_run_synchronously(*procedure) =>
            {
                if native::is_native_stub(self.procedure(*procedure)?) {
                    return Ok(false);
                }
                let arguments = match arguments {
                    CallArguments::None => Vec::new(),
                    CallArguments::Positional(values) => values
                        .iter()
                        .copied()
                        .map(|value| unsafe {
                            self.full_native_runtime_value(frame, slots, tags, value)
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                    CallArguments::ForwardCurrent => frame.args_list.values(),
                    CallArguments::ArgList(value) => {
                        let value =
                            unsafe { self.full_native_runtime_value(frame, slots, tags, *value)? };
                        arg_list_values(&value)?
                    }
                    CallArguments::Keyed(_) => return Ok(false),
                };
                let mut inline_frames = std::mem::take(&mut frame.full_native_inline_frames);
                if inline_frames.is_empty() {
                    let call = PendingCall {
                        procedure: *procedure,
                        arguments,
                        source: frame.source,
                        continuation: CallContinuation::Value { output_count: None },
                    };
                    let mut child = self.frame_for_call(call, None)?;
                    child.usr = frame.usr;
                    inline_frames.push(child);
                }
                match self.execute_frames_inner(&mut inline_frames, unsafe { &mut *fuel }, true)? {
                    FrameRun::Complete(value) => Some(value),
                    FrameRun::Yielded => {
                        frame.full_native_inline_frames = inline_frames;
                        *yielded = true;
                        return Ok(false);
                    }
                    FrameRun::Sleeping(_) => {
                        return Err(EcsVmError::Unsupported(format!(
                            "analysis marked procedure {procedure} non-suspending but it slept"
                        )));
                    }
                    FrameRun::WaitingForPrompt { .. } => {
                        return Err(EcsVmError::Unsupported(format!(
                            "analysis marked procedure {procedure} non-suspending but it prompted"
                        )));
                    }
                }
            }
            _ => return Ok(false),
        };
        let result = frame
            .procedure
            .blocks
            .get(block_index)
            .filter(|candidate| candidate.id.0 == block)
            .and_then(|block| block.instructions.get(instruction))
            .and_then(|instruction| instruction.result);
        if let Some(result) = result {
            let value = completed.ok_or_else(|| {
                EcsVmError::Unsupported("native intrinsic omitted its result".into())
            })?;
            let native = self.full_native_transport_value(&value);
            let (payload, tag) = rustydream_jit::encode_native_value(native);
            unsafe {
                *slots.add(result.0 as usize) = payload;
                *tags.add(result.0 as usize) = tag;
            }
            // Keep the canonical object beside its compact tagged mirror.
            // Identity-only tags can outlive the transient handle table at a
            // scheduler boundary, and a later intrinsic in the same block
            // must still be able to consume the exact list/tuple/string.
            frame.values.insert(result, value.clone());
            frame
                .full_native_canonical_spills
                .insert(result, value.clone());

            // OpenDream multi-output instructions materialize one MIR tuple
            // followed by TupleElement projections. Cranelift fuses those
            // projections, so the runtime boundary must scatter each element
            // into its resident SSA slot instead of leaving only an opaque
            // tuple marker for the generated code to consume.
            if let DmValue::Tuple(elements) = value {
                let layout = self
                    .native_tuple_projection_layouts
                    .get(&(frame.procedure_id, block, result.0))
                    .map(Vec::as_slice)
                    .map(std::ptr::from_ref);
                // The layout map is immutable after VM construction. Taking
                // this raw slice pointer permits mutable handle registration
                // below without cloning/allocating the descriptor vector.
                let projections = layout.map(|layout| unsafe { &*layout }).unwrap_or_default();
                for &(projected, index) in projections {
                    let Some(value) = elements.get(index as usize).cloned() else {
                        continue;
                    };
                    let native = self.full_native_transport_value(&value);
                    let (payload, tag) = rustydream_jit::encode_native_value(native);
                    unsafe {
                        *slots.add(projected.0 as usize) = payload;
                        *tags.add(projected.0 as usize) = tag;
                        // Marker 2 means this exact producer invocation
                        // pre-materialized the following projection. The
                        // projection consumes it into ordinary dirty state 1.
                        *dirty.add(projected.0 as usize) = 2;
                    }
                    frame.values.insert(projected, value.clone());
                    frame.full_native_canonical_spills.insert(projected, value);
                }
            }
        } else if completed.is_some() {
            return Err(EcsVmError::Unsupported(
                "result-less native intrinsic produced a value".into(),
            ));
        }
        Ok(true)
    }

    /// Resolve one OpenDream reference against the authoritative native
    /// frame. `cursor` tracks the SSA inputs consumed by indexed and explicit
    /// owner references. This is the narrow runtime-intrinsic path: it avoids
    /// materializing the frame's complete values/locals maps.
    fn full_native_reference_value(
        &mut self,
        frame: &ExecutionFrame,
        continuation: &rustydream_jit::NativeContinuation,
        kind: u8,
        payload: Option<u32>,
        inputs: &[ValueId],
        cursor: &mut usize,
        expression_field: bool,
    ) -> Result<DmValue, EcsVmError> {
        Ok(match (kind, payload) {
            (0, _) => DmValue::Null,
            (1, _) => frame.source.map(DmValue::Entity).unwrap_or(DmValue::Null),
            (2, _) => frame.return_value.clone(),
            (3, _) => frame.usr.map(DmValue::Entity).unwrap_or(DmValue::Null),
            (4, _) => DmValue::List(frame.args_list.clone()),
            (5, _) => self.dm_world.map(DmValue::Entity).ok_or_else(|| {
                EcsVmError::Unsupported("world reference before singleton allocation".into())
            })?,
            (7, _) => {
                let collection = inputs.get(*cursor).copied().ok_or_else(|| {
                    EcsVmError::Unsupported("native list reference omitted collection".into())
                })?;
                let key = inputs.get(*cursor + 1).copied().ok_or_else(|| {
                    EcsVmError::Unsupported("native list reference omitted key".into())
                })?;
                *cursor += 2;
                let collection = self.full_native_request_value(frame, continuation, collection)?;
                let key = self.full_native_request_value(frame, continuation, key)?;
                self.list_get(&collection, &key)?
            }
            (8, Some(index)) => frame
                .arguments
                .get(index as usize)
                .cloned()
                .ok_or(EcsVmError::InvalidArgument(index as u8))?,
            (9, Some(index)) => self
                .native_tier
                .full_local_value(continuation, index as usize)
                .and_then(|value| self.materialize_native_value(value).ok())
                .or_else(|| frame.locals.get(index as usize).cloned())
                .ok_or(EcsVmError::InvalidLocal(index as u8))?,
            (10, Some(index)) => self
                .world
                .resource::<DmGlobals>()
                .0
                .get(index as usize)
                .cloned()
                .ok_or(EcsVmError::InvalidGlobal(index))?,
            (11, Some(index)) => DmValue::Procedure(index),
            (12, Some(name)) => {
                let owner = inputs.get(*cursor).copied().ok_or_else(|| {
                    EcsVmError::Unsupported("native field reference omitted owner".into())
                })?;
                *cursor += 1;
                let DmValue::Entity(entity) =
                    self.full_native_request_value(frame, continuation, owner)?
                else {
                    return Err(EcsVmError::ExpectedEntity);
                };
                let name = self.reference_name(Some(name))?;
                if expression_field {
                    self.dereference_expression_field(entity, &name)?
                } else {
                    self.load_field(entity, &name)?
                }
            }
            (13, Some(name)) => {
                let entity = frame.source.ok_or(EcsVmError::ExpectedEntity)?;
                let name = self.reference_name(Some(name))?;
                if expression_field {
                    self.dereference_expression_field(entity, &name)?
                } else {
                    self.load_field(entity, &name)?
                }
            }
            other => {
                return Err(EcsVmError::Unsupported(format!(
                    "native reference {other:?}"
                )));
            }
        })
    }

    fn full_native_resident_value(
        &self,
        frame: &ExecutionFrame,
        continuation: &rustydream_jit::NativeContinuation,
        value: ValueId,
    ) -> Option<rustydream_jit::NativeValue> {
        let direct = |value: ValueId| {
            continuation
                .spills
                .get(value.0 as usize)
                .copied()
                .flatten()
                .or_else(|| {
                    self.native_tier
                        .full_resident_value(continuation, value.0 as usize)
                })
        };
        if let Some(value) = direct(value) {
            return Some(value);
        }
        let block = frame
            .procedure
            .blocks
            .iter()
            .find(|block| Some(block.id.0) == continuation.block)?;
        let parameter = block
            .parameters
            .iter()
            .position(|parameter| parameter.value == value)?;
        frame.procedure.blocks.iter().find_map(|predecessor| {
            let candidates: Vec<&[ValueId]> = match &predecessor.terminator {
                Terminator::Jump { target, arguments } if *target == block.id => vec![arguments],
                Terminator::Branch {
                    when_true,
                    true_arguments,
                    when_false,
                    false_arguments,
                    ..
                } => {
                    let mut edges = Vec::new();
                    if *when_true == block.id {
                        edges.push(true_arguments.as_slice());
                    }
                    if *when_false == block.id {
                        edges.push(false_arguments.as_slice());
                    }
                    edges
                }
                Terminator::OpenDreamBranch {
                    fallthrough,
                    fallthrough_arguments,
                    target,
                    target_arguments,
                    ..
                } => {
                    let mut edges = Vec::new();
                    if *fallthrough == block.id {
                        edges.push(fallthrough_arguments.as_slice());
                    }
                    if *target == block.id {
                        edges.push(target_arguments.as_slice());
                    }
                    edges
                }
                _ => Vec::new(),
            };
            candidates
                .into_iter()
                .filter_map(|arguments| arguments.get(parameter).copied())
                .find_map(direct)
        })
    }

    fn complete_frame_full_instruction(
        &mut self,
        frame: &mut ExecutionFrame,
        result: Option<&DmValue>,
    ) -> Result<(), EcsVmError> {
        if !self.native_full_enabled {
            return Ok(());
        }
        if let Some(value) = result
            && let Some(result_id) = frame
                .full_native_continuation
                .as_ref()
                .and_then(|continuation| continuation.host_request)
                .filter(|request| !request.terminator)
                .and_then(|request| {
                    frame
                        .procedure
                        .blocks
                        .iter()
                        .find(|block| block.id.0 == request.block)
                        .and_then(|block| block.instructions.get(request.instruction))
                        .and_then(|instruction| instruction.result)
                })
        {
            frame
                .full_native_canonical_spills
                .insert(result_id, value.clone());
        }
        let projection_values = frame
            .full_native_continuation
            .as_ref()
            .and_then(|continuation| continuation.host_request)
            .filter(|request| !request.terminator)
            .and_then(|request| {
                let block = frame
                    .procedure
                    .blocks
                    .iter()
                    .find(|block| block.id.0 == request.block)?;
                let producer = block.instructions.get(request.instruction)?;
                let tuple = producer.result?;
                let DmValue::Tuple(elements) = result? else {
                    return None;
                };
                Some(
                    block
                        .instructions
                        .iter()
                        .filter_map(|candidate| match (&candidate.operation, candidate.result) {
                            (
                                Operation::TupleElement {
                                    tuple: source,
                                    index,
                                },
                                Some(projected),
                            ) if *source == tuple => elements
                                .get(*index as usize)
                                .cloned()
                                .map(|value| (projected, value)),
                            _ => None,
                        })
                        .collect::<Vec<_>>(),
                )
            })
            .unwrap_or_default();
        let continuation = frame.full_native_continuation.take().ok_or_else(|| {
            EcsVmError::Unsupported("full native instruction lost its continuation".into())
        })?;
        let mut continuation = continuation;
        let mutates_locals = continuation.host_request.is_some_and(|request| {
            !request.terminator
                && frame
                    .procedure
                    .blocks
                    .iter()
                    .find(|block| block.id.0 == request.block)
                    .and_then(|block| block.instructions.get(request.instruction))
                    .is_some_and(|instruction| operation_may_mutate_locals(&instruction.operation))
        });
        if mutates_locals {
            let locals = frame
                .locals
                .iter()
                .map(|value| self.full_native_transport_value(value))
                .collect::<Vec<_>>();
            if !self
                .native_tier
                .synchronize_full_locals(&mut continuation, &locals)
            {
                return Err(EcsVmError::Unsupported(
                    "full native local synchronization lost its procedure".into(),
                ));
            }
        }
        let native_result = result.map(|value| self.full_native_transport_value(value));
        let request = continuation.host_request;
        let mut continuation = self
            .native_tier
            .complete_full_instruction(continuation, native_result)
            .ok_or_else(|| {
                EcsVmError::Unsupported(format!(
                    "full native instruction result or successor did not match MIR: request={request:?} result={native_result:?} frame=({:?}, {})",
                    frame.block_id,
                    frame.instruction.saturating_sub(1)
                ))
            })?;
        for (projected, value) in projection_values {
            let native = self.full_native_transport_value(&value);
            if !self.native_tier.synchronize_full_spill(
                &mut continuation,
                projected.0 as usize,
                native,
                2,
            ) {
                return Err(EcsVmError::Unsupported(format!(
                    "full native tuple projection {:?} could not be published",
                    projected
                )));
            }
            frame.values.insert(projected, value.clone());
            frame.full_native_canonical_spills.insert(projected, value);
        }
        frame.full_native_continuation = Some(continuation);
        Ok(())
    }

    fn enter_frame_block_from_terminator(
        &mut self,
        frame: &mut ExecutionFrame,
        target: BlockId,
        incoming: Vec<DmValue>,
    ) -> Result<(), EcsVmError> {
        if self.native_full_enabled {
            let target_index = Self::block_index(&frame.procedure, frame.procedure_id, target)?;
            let parameters = &frame.procedure.blocks[target_index].parameters;
            if parameters.len() != incoming.len() {
                return Err(EcsVmError::Unsupported(
                    "full native block argument arity changed after verification".into(),
                ));
            }
            let native_incoming = parameters
                .iter()
                .zip(&incoming)
                .map(|(parameter, value)| {
                    (parameter.value.0, self.full_native_transport_value(value))
                })
                .collect::<Vec<_>>();
            let continuation = frame.full_native_continuation.take().ok_or_else(|| {
                EcsVmError::Unsupported("full native terminator lost its continuation".into())
            })?;
            let mut continuation = continuation;
            let locals = frame
                .locals
                .iter()
                .map(|value| self.full_native_transport_value(value))
                .collect::<Vec<_>>();
            if !self
                .native_tier
                .synchronize_full_locals(&mut continuation, &locals)
            {
                return Err(EcsVmError::Unsupported(
                    "full native terminator local synchronization lost its procedure".into(),
                ));
            }
            let continuation = self
                .native_tier
                .complete_full_terminator(continuation, target.0, &native_incoming)
                .ok_or_else(|| {
                    EcsVmError::Unsupported(
                        "full native terminator target did not match MIR".into(),
                    )
                })?;
            frame.full_native_continuation = Some(continuation);
        }
        Self::enter_frame_block(frame, target, incoming)?;
        Ok(())
    }

    fn try_native_reentry(
        &mut self,
        frame: &mut ExecutionFrame,
        fuel: &mut usize,
    ) -> Result<Option<FrameEffect>, EcsVmError> {
        if !self.native_regions_enabled {
            return Ok(None);
        }
        if !self
            .native_tier
            .has_region(frame.procedure_id, frame.block_id.0, frame.instruction)
        {
            return Ok(None);
        }
        self.check_native_deadline(frame.procedure_id, frame.block_id)?;
        if frame.args_list_is_live {
            let revision = frame.args_list.revision();
            if revision != frame.observed_args_revision {
                for (index, value) in frame
                    .args_list
                    .values()
                    .into_iter()
                    .take(frame.arguments.len())
                    .enumerate()
                {
                    frame.arguments[index] = value;
                }
                frame.observed_args_revision = revision;
            }
        }
        let Some((fuel_cost, required_arguments, required_spills, required_locals)) = self
            .native_tier
            .region_input_requirements(frame.procedure_id, frame.block_id.0, frame.instruction)
        else {
            return Ok(None);
        };
        if fuel_cost < self.native_region_min_instructions {
            return Ok(None);
        }
        let mut arguments = vec![None; frame.arguments.len()];
        for &index in required_arguments {
            let Some(value) = frame.arguments.get(index) else {
                return Ok(None);
            };
            arguments[index] = self.native_scalar_value(value);
        }
        let mut spills = vec![None; frame.values.0.len()];
        for &index in required_spills {
            let Some(value) = frame.values.0.get(index).and_then(Option::as_ref) else {
                return Ok(None);
            };
            spills[index] = self.native_scalar_value(value);
        }
        let mut locals = vec![None; frame.locals.len()];
        for &index in required_locals {
            let Some(value) = frame.locals.get(index) else {
                return Ok(None);
            };
            locals[index] = self.native_scalar_value(value);
        }
        let fuel_before = *fuel;
        let poll = self.native_tier.poll_region_partial_values(
            frame.procedure_id,
            &arguments,
            frame.block_id.0,
            frame.instruction,
            spills,
            &locals,
            fuel,
        );
        self.record_native_safepoints(
            frame.procedure_id,
            frame.block_id,
            frame.block_index,
            frame.instruction,
            fuel_before.saturating_sub(*fuel),
        )?;
        match poll {
            rustydream_jit::NativePoll::Complete(value) => Ok(Some(FrameEffect::Return(
                self.materialize_native_value(value)?,
            ))),
            rustydream_jit::NativePoll::CompleteImplicitReturn => Err(EcsVmError::Unsupported(
                "legacy native region produced a full-dispatcher completion".into(),
            )),
            rustydream_jit::NativePoll::Deoptimized(continuation) => {
                self.install_native_deoptimization(frame, &continuation)?;
                Ok(None)
            }
            rustydream_jit::NativePoll::HostRequest(continuation) => {
                self.install_native_host_request(frame, &continuation)?;
                Ok(None)
            }
            rustydream_jit::NativePoll::Yielded(continuation) => {
                frame.native_continuation = Some(continuation);
                Err(EcsVmError::BudgetExhausted)
            }
            rustydream_jit::NativePoll::NotCompiled => Ok(None),
        }
    }

    fn dispatch_call(
        &mut self,
        frames: &mut Vec<ExecutionFrame>,
        call: PendingCall,
        return_to: Option<ValueId>,
        fuel: &mut usize,
    ) -> Result<Option<DmValue>, EcsVmError> {
        trace_procedure_call("dispatch", call.procedure, &call.arguments);
        static ROOT_CALLS: AtomicU64 = AtomicU64::new(0);
        if frames
            .iter()
            .any(|frame| trace_procedure(frame.procedure_id))
        {
            let sample = ROOT_CALLS.fetch_add(1, Ordering::Relaxed);
            if sample < 256 || sample.is_power_of_two() {
                eprintln!(
                    "DM_ROOT_CALL_TRACE sample={sample} depth={} callee={} arguments={:?}",
                    frames.len(),
                    call.procedure,
                    call.arguments
                );
            }
        }
        // An explicit null `usr` is meaningful (the master controller and
        // world startup deliberately clear it). Only a root host call without
        // a caller inherits its source as usr.
        let inherited_usr = frames.last().map(|frame| frame.usr).unwrap_or(call.source);
        if !self.native_full_enabled
            && self.native_atomic_enabled
            && (self.native_direct_enabled
                || !self.native_tier.is_direct_call_function(call.procedure))
            && self
                .native_tier
                .accepts_arity(call.procedure, call.arguments.len())
            && !native::is_native_stub(self.procedure(call.procedure)?)
        {
            let tagged_arguments = call
                .arguments
                .iter()
                .map(|value| self.native_scalar_value(value))
                .collect::<Option<Vec<_>>>();
            if let Some(arguments) = tagged_arguments {
                let entry = self.procedure(call.procedure)?.entry;
                let block_index =
                    Self::block_index(self.procedure(call.procedure)?, call.procedure, entry)?;
                self.check_native_deadline(call.procedure, entry)?;
                let fuel_before = *fuel;
                let poll = self
                    .native_tier
                    .poll_values(call.procedure, &arguments, fuel);
                self.record_native_safepoints(
                    call.procedure,
                    entry,
                    block_index,
                    0,
                    fuel_before.saturating_sub(*fuel),
                )?;
                match poll {
                    rustydream_jit::NativePoll::Complete(value) => {
                        self.record_invocation(call.procedure);
                        let value = self.materialize_native_value(value)?;
                        return self.complete_call(
                            frames,
                            return_to,
                            call.continuation,
                            value,
                            fuel,
                        );
                    }
                    rustydream_jit::NativePoll::CompleteImplicitReturn => {
                        return Err(EcsVmError::Unsupported(
                            "atomic native call produced a full-dispatcher completion".into(),
                        ));
                    }
                    rustydream_jit::NativePoll::Yielded(continuation) => {
                        let mut frame = self.frame_for_call(call, return_to)?;
                        frame.usr = inherited_usr;
                        frame.native_continuation = Some(continuation);
                        frames.push(frame);
                        return Ok(None);
                    }
                    rustydream_jit::NativePoll::Deoptimized(continuation) => {
                        let mut frame = self.frame_for_call(call, return_to)?;
                        frame.usr = inherited_usr;
                        self.install_native_deoptimization(&mut frame, &continuation)?;
                        frames.push(frame);
                        return Ok(None);
                    }
                    rustydream_jit::NativePoll::HostRequest(continuation) => {
                        let mut frame = self.frame_for_call(call, return_to)?;
                        frame.usr = inherited_usr;
                        self.install_native_host_request(&mut frame, &continuation)?;
                        frames.push(frame);
                        return Ok(None);
                    }
                    rustydream_jit::NativePoll::NotCompiled => {}
                }
            }
        }
        let native_result =
            match self.execute_native(call.procedure, &call.arguments, call.source, frames) {
                Ok(result) => result,
                Err(error) => {
                    if let Some(entity) = construction_entity(&call.continuation) {
                        let _ = self.delete(entity);
                    }
                    return Err(error);
                }
            };
        // The call instruction itself consumes MIR fuel, but native bodies do
        // not. Charge the dispatch boundary as well so native-heavy loops and
        // repeated native fall-through cannot stretch one scheduler quantum
        // without bound. If this reaches zero, the completed native call or
        // newly-pushed MIR frame remains intact and yields on the next loop.
        *fuel = fuel.saturating_sub(1);
        if let Some(value) = native_result {
            self.complete_call(frames, return_to, call.continuation, value, fuel)
        } else if native::is_native_stub(self.procedure(call.procedure)?) {
            self.record_invocation(call.procedure);
            self.complete_call(frames, return_to, call.continuation, DmValue::Null, fuel)
        } else if self
            .module
            .procedure_attributes
            .get(&call.procedure)
            .is_some_and(|attributes| attributes & (1 << 5) != 0)
            && matches!(&call.continuation, CallContinuation::Value { .. })
        {
            let mut frame = self.frame_for_call(call, return_to)?;
            frame.usr = inherited_usr;
            frame.detach_on_suspend = true;
            frames.push(frame);
            Ok(None)
        } else {
            let construction = construction_entity(&call.continuation);
            match self.frame_for_call(call, return_to) {
                Ok(mut frame) => {
                    frame.usr = inherited_usr;
                    frames.push(frame);
                    Ok(None)
                }
                Err(error) => {
                    if let Some(entity) = construction {
                        let _ = self.delete(entity);
                    }
                    Err(error)
                }
            }
        }
    }

    fn complete_call(
        &mut self,
        frames: &mut Vec<ExecutionFrame>,
        return_to: Option<ValueId>,
        continuation: CallContinuation,
        value: DmValue,
        fuel: &mut usize,
    ) -> Result<Option<DmValue>, EcsVmError> {
        let value = match continuation {
            CallContinuation::Value { output_count } => {
                if let Some(output_count) = output_count {
                    normalize_opendream_result(Some(value), output_count)?.unwrap_or(DmValue::Null)
                } else {
                    value
                }
            }
            CallContinuation::ConstructorInitializer {
                entity,
                arguments,
                new_procedure: Some(procedure),
                output_count,
            } => {
                return self.dispatch_call(
                    frames,
                    PendingCall {
                        procedure,
                        arguments,
                        source: Some(entity),
                        continuation: CallContinuation::ConstructorNew {
                            entity,
                            output_count,
                        },
                    },
                    return_to,
                    fuel,
                );
            }
            CallContinuation::ConstructorInitializer {
                entity,
                new_procedure: None,
                output_count,
                ..
            }
            | CallContinuation::ConstructorNew {
                entity,
                output_count,
            } => match normalize_opendream_result(Some(DmValue::Entity(entity)), output_count) {
                Ok(result) => result.unwrap_or(DmValue::Null),
                Err(error) => {
                    let _ = self.delete(entity);
                    return Err(error);
                }
            },
            CallContinuation::DeleteObject {
                entity,
                output_count,
            } => {
                self.finalize_delete(entity)?;
                normalize_opendream_result(None, output_count)?.unwrap_or(DmValue::Null)
            }
        };
        if let Some(parent) = frames.last_mut() {
            trace_procedure_result(parent, return_to, &value);
            if let Some(id) = return_to {
                parent.values.insert(id, value.clone());
            }
            self.complete_frame_full_instruction(parent, return_to.is_some().then_some(&value))?;
            Ok(None)
        } else {
            Ok(Some(value))
        }
    }

    fn cleanup_failed_constructions(&mut self, frames: &[ExecutionFrame]) {
        let mut entities = Vec::new();
        let mut pending = frames.iter().collect::<Vec<_>>();
        while let Some(frame) = pending.pop() {
            if let Some(entity) = construction_entity(&frame.continuation) {
                if !entities.contains(&entity) {
                    entities.push(entity);
                }
            }
            pending.extend(frame.full_native_inline_frames.iter());
        }
        for entity in entities.into_iter().rev() {
            let _ = self.delete(entity);
        }
    }

    fn advance_frame(
        &mut self,
        frame: &mut ExecutionFrame,
        fuel: &mut usize,
    ) -> Result<FrameEffect, EcsVmError> {
        if let Some(continuation) = frame.native_continuation.take() {
            self.check_native_deadline(frame.procedure_id, frame.block_id)?;
            let fuel_before = *fuel;
            let poll = self.native_tier.resume(continuation.clone(), fuel);
            self.record_native_safepoints(
                frame.procedure_id,
                frame.block_id,
                frame.block_index,
                frame.instruction,
                fuel_before.saturating_sub(*fuel),
            )?;
            match poll {
                rustydream_jit::NativePoll::Complete(value) => {
                    return Ok(FrameEffect::Return(self.materialize_native_value(value)?));
                }
                rustydream_jit::NativePoll::CompleteImplicitReturn => {
                    return Err(EcsVmError::Unsupported(
                        "legacy native resume produced a full-dispatcher completion".into(),
                    ));
                }
                rustydream_jit::NativePoll::Yielded(next) => {
                    frame.native_continuation = Some(next);
                    return Err(EcsVmError::BudgetExhausted);
                }
                rustydream_jit::NativePoll::Deoptimized(continuation) => {
                    self.install_native_deoptimization(frame, &continuation)?;
                }
                rustydream_jit::NativePoll::HostRequest(continuation) => {
                    self.install_native_host_request(frame, &continuation)?;
                }
                rustydream_jit::NativePoll::NotCompiled => {
                    self.install_native_deoptimization(frame, &continuation)?;
                }
            }
        }
        // Hold an independent immutable owner so instructions and terminators
        // can be borrowed while the rest of the frame is mutated.
        let procedure = Arc::clone(&frame.procedure);
        loop {
            // OpenDream ends a procedure as soon as its `src` has been
            // deleted (including on the first resume of a detached thread).
            // ECS deletion is an immediate despawn, so use identity presence
            // as the equivalent lifetime check before touching the next op.
            if frame
                .source
                .is_some_and(|source| self.world.get::<DmIdentity>(source).is_none())
            {
                return Ok(FrameEffect::Return(DmValue::Null));
            }
            if Some(frame.block_id) == frame.stop_before {
                return Ok(FrameEffect::Return(DmValue::Null));
            }
            if let Some(effect) = self.enter_full_native_boundary(frame, fuel)? {
                return Ok(effect);
            }
            // A direct native Jump/Branch may have installed a different
            // verified block while polling. Read the authoritative frame PC
            // only after that boundary; retaining the predecessor index here
            // would execute an instruction from the wrong block.
            let block_index = frame.block_index;
            let block_id = procedure.blocks[block_index].id;
            if !self.native_full_enabled
                && let Some(effect) = self.try_native_reentry(frame, fuel)?
            {
                return Ok(effect);
            }
            if let Some(instruction) = procedure.blocks[block_index]
                .instructions
                .get(frame.instruction)
            {
                // Reading the platform monotonic clock for every bytecode
                // instruction dominated large-program execution. Poll at a
                // bounded instruction interval; fuel remains exact and the
                // wall-clock timeout can overshoot by at most 4096 operations.
                if self.executed_instructions & 0x0fff == 0
                    && self
                        .active_deadline
                        .is_some_and(|deadline| Instant::now() >= deadline)
                {
                    return Err(EcsVmError::Unsupported(format!(
                        "execution deadline exceeded at procedure {} block {:?} after {} instructions",
                        frame.procedure_id, block_id, self.executed_instructions
                    )));
                }
                if !self.native_full_enabled {
                    if *fuel == 0 {
                        return Err(EcsVmError::BudgetExhausted);
                    }
                    *fuel -= 1;
                    self.executed_instructions += 1;
                    self.lifetime_mir_instructions =
                        self.lifetime_mir_instructions.saturating_add(1);
                    if self
                        .profile_interval
                        .is_some_and(|interval| self.executed_instructions % interval == 0)
                        && let Some(index) = self.procedure_index(frame.procedure_id)
                    {
                        self.profile_samples[index] += 1;
                        *self
                            .profile_locations
                            .entry((frame.procedure_id, block_index, frame.instruction))
                            .or_default() += 1;
                    }
                    if self
                        .progress_interval
                        .is_some_and(|interval| self.executed_instructions % interval == 0)
                    {
                        eprintln!(
                            "ECS_EXEC_PROGRESS instructions={} procedure={} block={:?} bytecode_offset={}",
                            self.executed_instructions,
                            frame.procedure_id,
                            block_id,
                            instruction.span.start
                        );
                    }
                }
                // `args` is a live list, but most MIR operations cannot observe
                // procedure arguments. Avoid an atomic load (and, previously,
                // an argument-vector walk) for every executed instruction.
                // Synchronize lazily immediately before an operation that can
                // actually read an argument reference.
                if frame.args_list_is_live && operation_may_read_arguments(&instruction.operation) {
                    let args_revision = frame.args_list.revision();
                    if args_revision != frame.observed_args_revision {
                        for (index, value) in frame
                            .args_list
                            .values()
                            .into_iter()
                            .take(frame.arguments.len())
                            .enumerate()
                        {
                            frame.arguments[index] = value;
                        }
                        frame.observed_args_revision = args_revision;
                    }
                }
                let arguments_before = (frame.args_list_is_live
                    && operation_may_mutate_arguments(&instruction.operation))
                .then(|| frame.arguments.clone());
                let slow_threshold = slow_operation_threshold();
                let operation_started = slow_threshold.map(|_| Instant::now());
                let effect_result = self.execute_operation(
                    &instruction.operation,
                    &frame.values,
                    &mut frame.arguments,
                    &mut frame.locals,
                    &mut frame.enumerators,
                    frame.source,
                    &mut frame.usr,
                    frame.procedure_id,
                    &mut frame.return_value,
                    &frame.args_list,
                );
                if let (Some(threshold), Some(started)) = (slow_threshold, operation_started)
                    && started.elapsed() >= threshold
                {
                    eprintln!(
                        "ECS_SLOW_OPERATION elapsed_ms={} procedure={} name={:?} block={:?} bytecode_offset={} operation={:?}",
                        started.elapsed().as_millis(),
                        frame.procedure_id,
                        frame.procedure.name,
                        block_id,
                        instruction.span.start,
                        instruction.operation
                    );
                }
                let effect = effect_result.map_err(|error| {
                    if let EcsVmError::Unsupported(message) = &error {
                        return EcsVmError::Unsupported(format!(
                            "procedure {} ({}) operation {:?}: {message}",
                            frame.procedure_id, frame.procedure.name, instruction.operation
                        ));
                    }
                    if matches!(
                        error,
                        EcsVmError::ExpectedEntity
                            | EcsVmError::ExpectedList
                            | EcsVmError::ExpectedProcedure
                            | EcsVmError::ExpectedNumber
                            | EcsVmError::InvalidEntity(_)
                            | EcsVmError::MissingValue(_)
                    ) {
                        EcsVmError::Unsupported(format!(
                            "procedure {} operation {:?}: {error}",
                            frame.procedure_id, instruction.operation
                        ))
                    } else {
                        error
                    }
                })?;
                if let Some(arguments_before) = arguments_before {
                    let mut synchronized_direct_argument = false;
                    for (index, value) in frame.arguments.iter().enumerate() {
                        if arguments_before.get(index) != Some(value) {
                            frame
                                .args_list
                                .set(DmValue::Number((index + 1) as f64), value.clone())?;
                            synchronized_direct_argument = true;
                        }
                    }
                    if synchronized_direct_argument {
                        frame.observed_args_revision = frame.args_list.revision();
                    }
                }
                frame.instruction += 1;
                match effect {
                    OperationEffect::Call(call) => {
                        return Ok(FrameEffect::Call {
                            call,
                            return_to: instruction.result,
                        });
                    }
                    OperationEffect::Prompt(request) => {
                        return Ok(FrameEffect::Prompt {
                            request,
                            return_to: instruction.result,
                        });
                    }
                    OperationEffect::Value(result) => {
                        trace_procedure_operation(frame, &instruction.operation, result.as_ref());
                        let mut full_instruction_completed = false;
                        if let Some(id) = instruction.result {
                            let result = result.ok_or_else(|| {
                                EcsVmError::Unsupported(
                                    "result-producing operation returned no value".into(),
                                )
                            })?;
                            if let DmValue::Tuple(mut tuple) = result {
                                let following = &procedure.blocks[block_index].instructions
                                    [frame.instruction..];
                                let projection_count = following
                                    .iter()
                                    .take_while(|candidate| {
                                        matches!(
                                            candidate.operation,
                                            Operation::TupleElement { tuple, .. } if tuple == id
                                        )
                                    })
                                    .count();
                                let projection_indices = following[..projection_count]
                                    .iter()
                                    .filter_map(|projection| match projection.operation {
                                        Operation::TupleElement { index, .. } => Some(index),
                                        _ => None,
                                    })
                                    .collect::<BTreeSet<_>>();
                                let tuple_used_later = procedure.blocks[block_index].instructions
                                    [frame.instruction + projection_count..]
                                    .iter()
                                    .any(|candidate| candidate.operation.values().contains(&id))
                                    || procedure.blocks[block_index]
                                        .terminator
                                        .values()
                                        .contains(&id);
                                if projection_count != 0
                                    && projection_indices.len() == projection_count
                                    && !tuple_used_later
                                    && *fuel >= projection_count
                                    // Full-native continuations retain tagged tuple projections
                                    // across host boundaries. Batching them here can replay a
                                    // consumed transport handle and replace a live list operand
                                    // with null on the following instruction. Keep full-native
                                    // projections on the canonical one-instruction path.
                                    && !self.native_full_enabled
                                {
                                    if self.native_full_enabled {
                                        let tuple_result = DmValue::Tuple(tuple.clone());
                                        self.complete_frame_full_instruction(
                                            frame,
                                            Some(&tuple_result),
                                        )?;
                                        full_instruction_completed = true;
                                    }
                                    for (relative, projection) in
                                        following[..projection_count].iter().enumerate()
                                    {
                                        *fuel -= 1;
                                        if self.native_full_enabled {
                                            self.record_native_safepoints(
                                                frame.procedure_id,
                                                block_id,
                                                block_index,
                                                frame.instruction + relative,
                                                1,
                                            )?;
                                        } else {
                                            self.executed_instructions += 1;
                                            self.lifetime_mir_instructions =
                                                self.lifetime_mir_instructions.saturating_add(1);
                                        }
                                        if self.profile_interval.is_some_and(|interval| {
                                            self.executed_instructions % interval == 0
                                        }) && let Some(index) =
                                            self.procedure_index(frame.procedure_id)
                                        {
                                            self.profile_samples[index] += 1;
                                            *self
                                                .profile_locations
                                                .entry((
                                                    frame.procedure_id,
                                                    block_index,
                                                    frame.instruction + relative,
                                                ))
                                                .or_default() += 1;
                                        }
                                        let Operation::TupleElement { index, .. } =
                                            projection.operation
                                        else {
                                            unreachable!()
                                        };
                                        let tuple_len = tuple.len();
                                        let value = tuple.get_mut(index as usize).ok_or(
                                            EcsVmError::InvalidTupleElement {
                                                index,
                                                length: tuple_len,
                                            },
                                        )?;
                                        let value = std::mem::replace(value, DmValue::Null);
                                        let output = projection.result.ok_or_else(|| {
                                            EcsVmError::Unsupported(
                                                "tuple projection has no result".into(),
                                            )
                                        })?;
                                        if self.native_full_enabled {
                                            self.complete_frame_full_instruction(
                                                frame,
                                                Some(&value),
                                            )?;
                                        }
                                        frame.values.insert(output, value);
                                    }
                                    frame.instruction += projection_count;
                                } else {
                                    frame.values.insert(id, DmValue::Tuple(tuple));
                                }
                            } else {
                                frame.values.insert(id, result);
                            }
                        }
                        let result = instruction
                            .result
                            .and_then(|id| frame.values.get(&id).cloned());
                        if !full_instruction_completed {
                            self.complete_frame_full_instruction(frame, result.as_ref())?;
                        }
                    }
                }
                continue;
            }
            if let Some(continuation) = frame.full_native_continuation.clone() {
                let required = match &procedure.blocks[block_index].terminator {
                    Terminator::Branch {
                        condition,
                        true_arguments,
                        false_arguments,
                        ..
                    } => std::iter::once(*condition)
                        .chain(true_arguments.iter().copied())
                        .chain(false_arguments.iter().copied())
                        .collect::<Vec<_>>(),
                    Terminator::OpenDreamBranch {
                        inputs,
                        condition,
                        fallthrough_arguments,
                        target_arguments,
                        ..
                    } => inputs
                        .iter()
                        .copied()
                        .chain(condition.iter().copied())
                        .chain(fallthrough_arguments.iter().copied())
                        .chain(target_arguments.iter().copied())
                        .collect::<Vec<_>>(),
                    Terminator::Jump { arguments, .. } => arguments.clone(),
                    Terminator::Return { value } => vec![*value],
                    _ => Vec::new(),
                };
                for value in required {
                    if frame.values.get(&value).is_some() {
                        continue;
                    }
                    if let Some(canonical) = frame.full_native_canonical_spills.get(&value).cloned()
                    {
                        frame.values.insert(value, canonical);
                        continue;
                    }
                    if let Some(native) =
                        self.full_native_resident_value(frame, &continuation, value)
                        && let Ok(canonical) = self.materialize_native_value(native)
                    {
                        frame.values.insert(value, canonical);
                    }
                }
            }
            let get = |id: &ValueId| {
                frame
                    .values
                    .get(id)
                    .cloned()
                    .ok_or_else(|| {
                        EcsVmError::Unsupported(format!(
                            "missing MIR value {id:?} at procedure {} block {:?} terminator {:?}; available={:?}",
                            frame.procedure_id,
                            frame.block_id,
                            procedure.blocks[block_index].terminator,
                            frame
                                .values
                                .0
                                .iter()
                                .enumerate()
                                .filter_map(|(index, value)| value.as_ref().map(|_| index))
                                .collect::<Vec<_>>()
                        ))
                    })
            };
            let terminator = &procedure.blocks[block_index].terminator;
            let exception_edge = &procedure.blocks[block_index].exception;
            match terminator {
                Terminator::Jump { target, arguments } => {
                    let incoming = arguments.iter().map(get).collect::<Result<_, _>>()?;
                    self.enter_frame_block_from_terminator(frame, *target, incoming)?;
                }
                Terminator::Branch {
                    condition,
                    when_true,
                    true_arguments,
                    when_false,
                    false_arguments,
                } => {
                    let branch = get(condition)?.truthy();
                    let selected = if branch {
                        true_arguments
                    } else {
                        false_arguments
                    };
                    let incoming = selected.iter().map(get).collect::<Result<_, _>>()?;
                    self.enter_frame_block_from_terminator(
                        frame,
                        if branch { *when_true } else { *when_false },
                        incoming,
                    )?;
                }
                Terminator::Return { value } => {
                    return Ok(FrameEffect::Return(match get(value)? {
                        // Tuples are MIR plumbing for OpenDream multi-output
                        // instructions, not a DM-visible value. Some return
                        // opcodes feed their sole output directly to the
                        // terminator without an explicit TupleElement.
                        DmValue::Tuple(mut values) if values.len() == 1 => values.remove(0),
                        value => value,
                    }));
                }
                Terminator::Unreachable => {
                    return Err(EcsVmError::Unsupported(
                        "reached unreachable terminator".into(),
                    ));
                }
                Terminator::OpenDreamBranch {
                    opcode: 0x65,
                    condition: None,
                    fallthrough,
                    fallthrough_arguments,
                    target,
                    target_arguments,
                    ..
                } => {
                    // JumpIfNullNoPop keeps the tested stack value on both edges,
                    // so lowering carries it as a successor argument rather than
                    // listing it among the consumed inputs.
                    let tested = target_arguments
                        .last()
                        .or_else(|| fallthrough_arguments.last())
                        .ok_or_else(|| {
                            EcsVmError::Unsupported(
                                "JumpIfNullNoPop has no carried stack value".into(),
                            )
                        })?;
                    let take_target = matches!(get(tested)?, DmValue::Null);
                    let selected = if take_target {
                        target_arguments
                    } else {
                        fallthrough_arguments
                    };
                    let incoming = selected.iter().map(get).collect::<Result<_, _>>()?;
                    Self::enter_frame_block(
                        frame,
                        if take_target { *target } else { *fallthrough },
                        incoming,
                    )?;
                }
                Terminator::OpenDreamBranch {
                    opcode: opcode @ (0x15 | 0x2f),
                    condition: None,
                    inputs,
                    fallthrough,
                    fallthrough_arguments,
                    target,
                    target_arguments,
                    ..
                } => {
                    let value = inputs.first().ok_or_else(|| {
                        EcsVmError::Unsupported(format!(
                            "boolean short-circuit opcode 0x{opcode:02x} has no input"
                        ))
                    })?;
                    let truthy = get(value)?.truthy();
                    let take_target = if *opcode == 0x2f { truthy } else { !truthy };
                    let selected = if take_target {
                        target_arguments
                    } else {
                        fallthrough_arguments
                    };
                    let incoming = selected.iter().map(get).collect::<Result<_, _>>()?;
                    Self::enter_frame_block(
                        frame,
                        if take_target { *target } else { *fallthrough },
                        incoming,
                    )?;
                }
                Terminator::OpenDreamBranch {
                    opcode: opcode @ (0x8d | 0x93),
                    operands,
                    inputs,
                    fallthrough,
                    fallthrough_arguments,
                    target,
                    target_arguments,
                    ..
                } => {
                    let tested = inputs
                        .first()
                        .map(get)
                        .transpose()?
                        .unwrap_or(DmValue::Null);
                    let matches = if *opcode == 0x8d {
                        operands.iter().find_map(|operand| match operand {
                            OpenDreamOperand::Float(case) => Some(matches!(
                                &tested,
                                DmValue::Number(value) if *value == *case as f64
                            )),
                            _ => None,
                        })
                    } else {
                        operands.iter().find_map(|operand| match operand {
                            OpenDreamOperand::String(id) => self
                                .module
                                .strings
                                .get(*id as usize)
                                .map(|case| matches!(&tested, DmValue::String(value) if value == case)),
                            _ => None,
                        })
                    }
                    .ok_or_else(|| {
                        EcsVmError::Unsupported(format!(
                            "switch opcode 0x{opcode:02x} has no case value"
                        ))
                    })?;
                    let selected = if matches {
                        target_arguments
                    } else {
                        fallthrough_arguments
                    };
                    let incoming = selected.iter().map(get).collect::<Result<_, _>>()?;
                    Self::enter_frame_block(
                        frame,
                        if matches { *target } else { *fallthrough },
                        incoming,
                    )?;
                }
                Terminator::OpenDreamBranch {
                    opcode: opcode @ (0x05 | 0x32),
                    inputs,
                    fallthrough,
                    fallthrough_arguments,
                    target,
                    target_arguments,
                    ..
                } => {
                    let operands = inputs.iter().map(get).collect::<Result<Vec<_>, _>>()?;
                    let matches = if *opcode == 0x32 {
                        let [value, case] = operands.as_slice() else {
                            return Err(EcsVmError::Unsupported(format!(
                                "switch case expects 2 inputs, got {}",
                                operands.len()
                            )));
                        };
                        binary(BinaryOperation::Equal, value.clone(), case.clone())?.truthy()
                    } else {
                        let [value, lower, upper] = operands.as_slice() else {
                            return Err(EcsVmError::Unsupported(format!(
                                "switch range expects 3 inputs, got {}",
                                operands.len()
                            )));
                        };
                        binary(BinaryOperation::GreaterEqual, value.clone(), lower.clone())?
                            .truthy()
                            && binary(BinaryOperation::LessEqual, value.clone(), upper.clone())?
                                .truthy()
                    };
                    let selected = if matches {
                        target_arguments
                    } else {
                        fallthrough_arguments
                    };
                    let incoming = selected.iter().map(get).collect::<Result<_, _>>()?;
                    Self::enter_frame_block(
                        frame,
                        if matches { *target } else { *fallthrough },
                        incoming,
                    )?;
                }
                Terminator::OpenDreamBranch {
                    condition: Some(condition),
                    fallthrough,
                    fallthrough_arguments,
                    target,
                    target_arguments,
                    ..
                } => {
                    let take_target = get(condition)?.truthy();
                    let selected = if take_target {
                        target_arguments
                    } else {
                        fallthrough_arguments
                    };
                    let incoming = selected.iter().map(get).collect::<Result<_, _>>()?;
                    Self::enter_frame_block(
                        frame,
                        if take_target { *target } else { *fallthrough },
                        incoming,
                    )?;
                }
                Terminator::OpenDreamBranch {
                    opcode: 0x3b,
                    operands,
                    fallthrough,
                    fallthrough_arguments,
                    target,
                    target_arguments,
                    ..
                } => {
                    let id = operands
                        .iter()
                        .find_map(|operand| match operand {
                            OpenDreamOperand::Enumerator(id) => Some(*id),
                            _ => None,
                        })
                        .ok_or_else(|| EcsVmError::Unsupported("Enumerate has no id".into()))?;
                    let next = frame.enumerators.get_mut(&id).and_then(|(items, index)| {
                        let value = items.get(*index).cloned();
                        *index += usize::from(value.is_some());
                        value
                    });
                    if let Some(value) = next {
                        let value = match value {
                            DmValue::Tuple(pair) => {
                                pair.into_iter().next().unwrap_or(DmValue::Null)
                            }
                            value => value,
                        };
                        let (kind, payload) = operands
                            .iter()
                            .find_map(|operand| match operand {
                                OpenDreamOperand::Reference { kind, payload } => {
                                    Some((*kind, *payload))
                                }
                                _ => None,
                            })
                            .ok_or_else(|| {
                                EcsVmError::Unsupported("Enumerate has no output".into())
                            })?;
                        match (kind, payload) {
                            (8, Some(index)) => {
                                *frame
                                    .arguments
                                    .get_mut(index as usize)
                                    .ok_or(EcsVmError::InvalidArgument(index as u8))? = value
                            }
                            (9, Some(index)) => {
                                *frame
                                    .locals
                                    .get_mut(index as usize)
                                    .ok_or(EcsVmError::InvalidLocal(index as u8))? = value
                            }
                            (10, Some(index)) => self.store_global(index, value)?,
                            (13, Some(name)) => {
                                let entity = frame.source.ok_or(EcsVmError::ExpectedEntity)?;
                                let name = self.reference_name(Some(name))?;
                                self.store_field(entity, &name, value)?;
                            }
                            other => {
                                return Err(EcsVmError::Unsupported(format!(
                                    "Enumerate output {other:?}"
                                )));
                            }
                        }
                        let incoming = fallthrough_arguments
                            .iter()
                            .map(get)
                            .collect::<Result<_, _>>()?;
                        self.enter_frame_block_from_terminator(frame, *fallthrough, incoming)?;
                    } else {
                        let incoming =
                            target_arguments.iter().map(get).collect::<Result<_, _>>()?;
                        self.enter_frame_block_from_terminator(frame, *target, incoming)?;
                    }
                }
                Terminator::OpenDreamBranch {
                    opcode: 0x43,
                    operands,
                    fallthrough,
                    fallthrough_arguments,
                    target,
                    target_arguments,
                    ..
                } => {
                    let id = operands
                        .iter()
                        .find_map(|operand| match operand {
                            OpenDreamOperand::Enumerator(id) => Some(*id),
                            _ => None,
                        })
                        .ok_or_else(|| {
                            EcsVmError::Unsupported("EnumerateAssoc has no id".into())
                        })?;
                    let next = frame.enumerators.get_mut(&id).and_then(|(items, index)| {
                        let value = items.get(*index).cloned();
                        *index += usize::from(value.is_some());
                        value
                    });
                    if let Some(value) = next {
                        let (key, associated) = match value {
                            DmValue::Tuple(mut pair) if pair.len() == 2 => {
                                let associated = pair.pop().unwrap();
                                (pair.pop().unwrap(), associated)
                            }
                            value => (value, DmValue::Null),
                        };
                        let references: Vec<_> = operands
                            .iter()
                            .filter_map(|operand| match operand {
                                OpenDreamOperand::Reference { kind, payload } => {
                                    Some((*kind, *payload))
                                }
                                _ => None,
                            })
                            .collect();
                        // OpenDream emits the two destinations in stack-pop
                        // order (associated-value destination, then key
                        // destination), rather than DM source order.
                        for ((kind, payload), value) in
                            references.into_iter().zip([associated, key])
                        {
                            match (kind, payload) {
                                (8, Some(index)) => frame.arguments[index as usize] = value,
                                (9, Some(index)) => frame.locals[index as usize] = value,
                                (10, Some(index)) => self.store_global(index, value)?,
                                other => {
                                    return Err(EcsVmError::Unsupported(format!(
                                        "EnumerateAssoc output {other:?}"
                                    )));
                                }
                            }
                        }
                        let incoming = fallthrough_arguments
                            .iter()
                            .map(get)
                            .collect::<Result<_, _>>()?;
                        self.enter_frame_block_from_terminator(frame, *fallthrough, incoming)?;
                    } else {
                        let incoming =
                            target_arguments.iter().map(get).collect::<Result<_, _>>()?;
                        self.enter_frame_block_from_terminator(frame, *target, incoming)?;
                    }
                }
                Terminator::OpenDreamBranch {
                    opcode: 0x8b,
                    operands,
                    inputs: _,
                    fallthrough,
                    fallthrough_arguments,
                    target,
                    target_arguments,
                    ..
                } => {
                    let (kind, payload) = operands
                        .iter()
                        .find_map(|operand| match operand {
                            OpenDreamOperand::Reference { kind, payload } => {
                                Some((*kind, *payload))
                            }
                            _ => None,
                        })
                        .ok_or_else(|| {
                            EcsVmError::Unsupported("reference branch has no reference".into())
                        })?;
                    let value = match (kind, payload) {
                        (0, _) => DmValue::Null,
                        (3, _) => frame.usr.map(DmValue::Entity).unwrap_or(DmValue::Null),
                        (1, _) => frame.source.map(DmValue::Entity).unwrap_or(DmValue::Null),
                        (2, _) => frame.return_value.clone(),
                        (4, _) => DmValue::List(frame.args_list.clone()),
                        (5, _) => self.dm_world.map(DmValue::Entity).ok_or_else(|| {
                            EcsVmError::Unsupported(
                                "world reference before singleton allocation".into(),
                            )
                        })?,
                        (8, Some(index)) => frame
                            .arguments
                            .get(index as usize)
                            .cloned()
                            .ok_or(EcsVmError::InvalidArgument(index as u8))?,
                        (9, Some(index)) => frame
                            .locals
                            .get(index as usize)
                            .cloned()
                            .ok_or(EcsVmError::InvalidLocal(index as u8))?,
                        (10, Some(index)) => self
                            .world
                            .resource::<DmGlobals>()
                            .0
                            .get(index as usize)
                            .cloned()
                            .ok_or(EcsVmError::InvalidGlobal(index))?,
                        (13, Some(name)) => {
                            let entity = frame.source.ok_or(EcsVmError::ExpectedEntity)?;
                            let name = self.reference_name(Some(name))?;
                            self.load_field(entity, &name)?
                        }
                        other => {
                            return Err(EcsVmError::Unsupported(format!(
                                "reference branch {other:?}"
                            )));
                        }
                    };
                    let take_target = !value.truthy();
                    let selected = if take_target {
                        target_arguments
                    } else {
                        fallthrough_arguments
                    };
                    let incoming = selected.iter().map(get).collect::<Result<_, _>>()?;
                    Self::enter_frame_block(
                        frame,
                        if take_target { *target } else { *fallthrough },
                        incoming,
                    )?;
                }
                Terminator::Spawn {
                    delay,
                    body,
                    body_arguments,
                    continuation,
                    continuation_arguments,
                } => {
                    let delay = match get(delay)? {
                        DmValue::Number(value) if value.is_finite() && value > 0.0 => {
                            value.ceil() as u64
                        }
                        _ => 0,
                    };
                    let body_incoming = body_arguments.iter().map(get).collect::<Result<_, _>>()?;
                    let wake_tick = self.world.resource::<DmClock>().0.saturating_add(delay);
                    let spawned = self
                        .world
                        .spawn((
                            MirFiber {
                                procedure: frame.procedure_id,
                                state: FiberState::Ready,
                            },
                            FiberExecution {
                                arguments: frame.arguments.clone(),
                                source: frame.source,
                                usr: frame.usr,
                                block: *body,
                                incoming: body_incoming,
                                stop_before: Some(*continuation),
                                wake_tick,
                            },
                            DetachedFiber,
                        ))
                        .id();
                    self.ready_fibers.push_back(spawned);
                    let incoming = continuation_arguments
                        .iter()
                        .map(get)
                        .collect::<Result<_, _>>()?;
                    self.enter_frame_block_from_terminator(frame, *continuation, incoming)?;
                }
                Terminator::Throw { value } => {
                    let exception = get(value)?;
                    if let Some(edge) = exception_edge {
                        let incoming = edge.arguments.iter().map(get).collect::<Result<_, _>>()?;
                        if let Some(local) = edge.exception_local {
                            *frame
                                .locals
                                .get_mut(local as usize)
                                .ok_or(EcsVmError::InvalidLocal(local))? = exception;
                        }
                        self.enter_frame_block_from_terminator(frame, edge.target, incoming)?;
                    } else {
                        return Err(EcsVmError::UncaughtThrow(exception));
                    }
                }
                other => return Err(EcsVmError::Unsupported(format!("terminator {other:?}"))),
            }
        }
    }

    fn execute_operation(
        &mut self,
        operation: &Operation,
        values: &ValueSlots,
        arguments: &mut [DmValue],
        locals: &mut [DmValue],
        enumerators: &mut EnumeratorSlots,
        source: Option<Entity>,
        usr_slot: &mut Option<Entity>,
        procedure_id: u32,
        return_value: &mut DmValue,
        args_list: &DmList,
    ) -> Result<OperationEffect, EcsVmError> {
        let usr = *usr_slot;
        let get = |id: &ValueId| values.get(id).cloned().ok_or(EcsVmError::MissingValue(*id));
        Ok(OperationEffect::Value(match operation {
            Operation::Constant { value } => Some(match value {
                ConstantValue::Null => DmValue::Null,
                ConstantValue::Number(value) => DmValue::Number(*value as f64),
                ConstantValue::String(id) => DmValue::String(
                    self.module
                        .strings
                        .get(*id as usize)
                        .cloned()
                        .unwrap_or_default(),
                ),
                ConstantValue::Type(id) => DmValue::Type(*id),
                ConstantValue::Procedure(id) => DmValue::Procedure(*id),
                ConstantValue::Resource(id) => self.resource_value(*id),
            }),
            Operation::Load { place } => Some(match place {
                Place::Argument(index) => arguments
                    .get(*index as usize)
                    .cloned()
                    .ok_or(EcsVmError::InvalidArgument(*index))?,
                Place::Local(index) => locals
                    .get(*index as usize)
                    .cloned()
                    .ok_or(EcsVmError::InvalidLocal(*index))?,
                Place::Global(index) => self
                    .world
                    .resource::<DmGlobals>()
                    .0
                    .get(*index as usize)
                    .cloned()
                    .ok_or(EcsVmError::InvalidGlobal(*index))?,
                Place::Field { object, name } => {
                    let DmValue::Entity(entity) = get(object)? else {
                        return Err(EcsVmError::ExpectedEntity);
                    };
                    let name = self
                        .module
                        .strings
                        .get(*name as usize)
                        .cloned()
                        .ok_or_else(|| EcsVmError::UnknownField(format!("string#{name}")))?;
                    self.load_field(entity, &name)?
                }
                Place::Index { collection, key } => {
                    let collection = get(collection)?;
                    let key = get(key)?;
                    self.list_get(&collection, &key)?
                }
            }),
            Operation::Store { place, value } => {
                let value = get(value)?;
                match place {
                    Place::Local(index) => {
                        *locals
                            .get_mut(*index as usize)
                            .ok_or(EcsVmError::InvalidLocal(*index))? = value
                    }
                    Place::Global(index) => self.store_global(*index, value)?,
                    Place::Field { object, name } => {
                        let DmValue::Entity(entity) = get(object)? else {
                            return Err(EcsVmError::ExpectedEntity);
                        };
                        let name = self
                            .module
                            .strings
                            .get(*name as usize)
                            .cloned()
                            .ok_or_else(|| EcsVmError::UnknownField(format!("string#{name}")))?;
                        self.store_field(entity, &name, value)?;
                    }
                    Place::Index { collection, key } => {
                        let collection = get(collection)?;
                        let key = get(key)?;
                        self.list_set(&collection, key, value)?;
                    }
                    Place::Argument(index) => {
                        *arguments
                            .get_mut(*index as usize)
                            .ok_or(EcsVmError::InvalidArgument(*index))? = value;
                    }
                }
                None
            }
            Operation::Binary {
                operation,
                lhs,
                rhs,
            } => {
                let lhs = get(lhs)?;
                let rhs = get(rhs)?;
                Some(
                    binary(*operation, lhs.clone(), rhs.clone()).map_err(|error| {
                        if error == EcsVmError::ExpectedNumber {
                            EcsVmError::Unsupported(format!(
                                "binary {operation:?} on {lhs:?} and {rhs:?}"
                            ))
                        } else {
                            error
                        }
                    })?,
                )
            }
            Operation::Unary { operation, value } => {
                Some(unary(self.runtime.as_ref(), *operation, get(value)?)?)
            }
            Operation::CreateList { values: items } => Some(DmValue::list(
                items.iter().map(get).collect::<Result<_, _>>()?,
            )),
            Operation::FormatString {
                template,
                values: items,
            } => {
                let template = self.module.strings.get(*template as usize).ok_or_else(|| {
                    EcsVmError::Unsupported(format!("invalid format string {template}"))
                })?;
                let items = items.iter().map(get).collect::<Result<Vec<_>, _>>()?;
                Some(DmValue::String(format_dm_string(
                    template,
                    &items,
                    |value| self.stringify(value),
                    |value| self.reference_string(value),
                )?))
            }
            Operation::OpenDream {
                opcode,
                operands,
                inputs,
                output_count,
            } => {
                return self.execute_opendream(
                    *opcode,
                    operands,
                    inputs,
                    *output_count,
                    values,
                    arguments,
                    source,
                    usr_slot,
                    locals,
                    enumerators,
                    procedure_id,
                    return_value,
                    args_list,
                );
            }
            Operation::Call {
                target: CallTarget::Global(id),
                arguments,
            } => {
                let arguments =
                    self.materialize_call_arguments(*id, arguments, values, &args_list.values())?;
                return Ok(OperationEffect::Call(PendingCall {
                    procedure: *id,
                    arguments,
                    source,
                    continuation: CallContinuation::Value { output_count: None },
                }));
            }
            Operation::Call {
                target: CallTarget::Virtual { receiver, name },
                arguments: call_arguments,
            } => {
                let name = self
                    .module
                    .strings
                    .get(*name as usize)
                    .cloned()
                    .unwrap_or_default();
                let receiver_value = get(receiver)?;
                if let DmValue::Entity(entity) = &receiver_value {
                    if self.world.get::<DmSavefile>(*entity).is_some() && name == "Flush" {
                        self.flush_savefile(*entity)?;
                        return Ok(OperationEffect::Value(Some(DmValue::Null)));
                    }
                }
                if matches!(
                    receiver_value,
                    DmValue::List(_) | DmValue::AssociativeList(_)
                ) && name == "Copy"
                {
                    if let CallArguments::Positional(ids) = call_arguments {
                        if !ids.is_empty() {
                            let values = list_reference(&receiver_value)?.values();
                            let number =
                                |offset: usize, default: usize| -> Result<usize, EcsVmError> {
                                    match ids
                                        .get(offset)
                                        .map(get)
                                        .transpose()?
                                        .unwrap_or(DmValue::Null)
                                    {
                                        DmValue::Number(value) if value.is_finite() => {
                                            Ok(if value <= 0.0 { 1 } else { value as usize })
                                        }
                                        DmValue::Null => Ok(default),
                                        _ => Err(EcsVmError::ExpectedNumber),
                                    }
                                };
                            let start = number(0, 1)?.min(values.len() + 1);
                            let end = number(1, values.len() + 1)?
                                .min(values.len() + 1)
                                .max(start);
                            let selected = values[start - 1..end - 1].to_vec();
                            let copy = DmList::new(selected.clone());
                            let associations =
                                list_reference(&receiver_value)?.association_entries();
                            for key in selected {
                                if let Some((_, associated)) =
                                    associations.iter().find(|(candidate, _)| candidate == &key)
                                {
                                    copy.set(key, associated.clone())?;
                                }
                            }
                            return Ok(OperationEffect::Value(Some(DmValue::List(copy))));
                        }
                    }
                    return Ok(OperationEffect::Value(Some(
                        self.copy_list(&receiver_value)?,
                    )));
                }
                if let DmValue::List(list) | DmValue::AssociativeList(list) = &receiver_value {
                    if name == "Join" {
                        let call_values = match call_arguments {
                            CallArguments::None => Vec::new(),
                            CallArguments::Positional(ids) => {
                                ids.iter().map(get).collect::<Result<Vec<_>, _>>()?
                            }
                            _ => {
                                return Err(EcsVmError::Unsupported(format!(
                                    "list.Join argument form {arguments:?}"
                                )));
                            }
                        };
                        let glue = call_values.first().map(dm_string).unwrap_or_default();
                        let numeric =
                            |offset: usize, default: usize| -> Result<usize, EcsVmError> {
                                match call_values.get(offset).cloned().unwrap_or(DmValue::Null) {
                                    DmValue::Number(value) if value.is_finite() && value >= 0.0 => {
                                        Ok(value as usize)
                                    }
                                    DmValue::Null => Ok(default),
                                    _ => Err(EcsVmError::ExpectedNumber),
                                }
                            };
                        let values = list.values();
                        let start = numeric(1, 1)?.max(1).min(values.len() + 1);
                        let mut end = numeric(2, 0)?;
                        if end == 0 {
                            end = values.len() + 1;
                        }
                        end = end.max(start).min(values.len() + 1);
                        return Ok(OperationEffect::Value(Some(DmValue::String(
                            values[start - 1..end - 1]
                                .iter()
                                .map(dm_string)
                                .collect::<Vec<_>>()
                                .join(&glue),
                        ))));
                    }
                    if name == "Find" {
                        let call_values = match call_arguments {
                            CallArguments::None => Vec::new(),
                            CallArguments::Positional(ids) => {
                                ids.iter().map(get).collect::<Result<Vec<_>, _>>()?
                            }
                            _ => {
                                return Err(EcsVmError::Unsupported(format!(
                                    "list.Find argument form {arguments:?}"
                                )));
                            }
                        };
                        let needle = call_values.first().cloned().unwrap_or(DmValue::Null);
                        let index = |offset: usize, default: usize| -> Result<usize, EcsVmError> {
                            match call_values.get(offset).cloned().unwrap_or(DmValue::Null) {
                                DmValue::Number(value) if value.is_finite() && value >= 0.0 => {
                                    Ok(value as usize)
                                }
                                DmValue::Null => Ok(default),
                                _ => Err(EcsVmError::ExpectedNumber),
                            }
                        };
                        return Ok(OperationEffect::Value(Some(DmValue::Number(list.find(
                            &needle,
                            index(1, 1)?,
                            index(2, 0)?,
                        )
                            as f64))));
                    }
                    if matches!(
                        name.as_str(),
                        "Cut" | "Insert" | "Swap" | "Add" | "Remove" | "RemoveAll"
                    ) {
                        let call_values = match call_arguments {
                            CallArguments::None => Vec::new(),
                            CallArguments::Positional(ids) => {
                                ids.iter().map(get).collect::<Result<Vec<_>, _>>()?
                            }
                            _ => {
                                return Err(EcsVmError::Unsupported(format!(
                                    "list.Cut argument form {arguments:?}"
                                )));
                            }
                        };
                        let index = |offset: usize, default: usize| -> Result<usize, EcsVmError> {
                            match call_values.get(offset).cloned().unwrap_or(DmValue::Null) {
                                DmValue::Number(value) if value.is_finite() && value >= 0.0 => {
                                    Ok(value as usize)
                                }
                                DmValue::Null => Ok(default),
                                _ => Err(EcsVmError::ExpectedNumber),
                            }
                        };
                        if name == "Remove" {
                            let mut removed = false;
                            for item in &call_values {
                                removed |= list.remove(item);
                            }
                            return Ok(OperationEffect::Value(Some(DmValue::Number(
                                removed as u8 as f64,
                            ))));
                        } else if name == "RemoveAll" {
                            let mut removed = 0usize;
                            for item in &call_values {
                                while list.remove(item) {
                                    removed += 1;
                                }
                            }
                            return Ok(OperationEffect::Value(Some(DmValue::Number(
                                removed as f64,
                            ))));
                        } else if name == "Add" {
                            for item in call_values {
                                let items = match item {
                                    DmValue::List(other) | DmValue::AssociativeList(other) => {
                                        other.values()
                                    }
                                    item => vec![item],
                                };
                                for item in items {
                                    list.push(item)?;
                                }
                            }
                        } else if name == "Cut" {
                            let start = index(0, 1)?;
                            let end = index(1, 0)?;
                            list.cut(start, end);
                        } else if name == "Swap" {
                            list.swap(index(0, 0)?, index(1, 0)?)?;
                        } else {
                            let mut at = index(0, list.len() + 1)?;
                            for value in call_values.iter().skip(1) {
                                match value {
                                    DmValue::List(other) | DmValue::AssociativeList(other) => {
                                        for item in other.values() {
                                            list.insert(at, item);
                                            at += 1;
                                        }
                                    }
                                    value => {
                                        list.insert(at, value.clone());
                                        at += 1;
                                    }
                                }
                            }
                        }
                        return Ok(OperationEffect::Value(Some(DmValue::Null)));
                    }
                }
                let DmValue::Entity(receiver) = receiver_value else {
                    return Err(EcsVmError::DmRuntime(format!(
                        "virtual call `{name}` on {receiver_value:?}; frame_arguments={arguments:?}; locals={locals:?}"
                    )));
                };
                if name == "Find"
                    && let CallArguments::Positional(ids) = call_arguments
                    && let Some(input_id) = ids.first()
                    && let Some(DmValue::String(input)) = values.get(input_id)
                {
                    let position =
                        |offset: usize| match ids.get(offset).and_then(|id| values.get(id)) {
                            Some(DmValue::Number(value)) if value.is_finite() && *value >= 1.0 => {
                                Some(*value as usize)
                            }
                            _ => None,
                        };
                    if let Some(value) =
                        self.execute_regex_find_borrowed(receiver, input, position(1), position(2))?
                    {
                        return Ok(OperationEffect::Value(Some(value)));
                    }
                }
                let regex_arguments = match call_arguments {
                    CallArguments::None => Vec::new(),
                    CallArguments::Positional(ids) => {
                        ids.iter().map(get).collect::<Result<Vec<_>, _>>()?
                    }
                    _ => Vec::new(),
                };
                if let Some(value) = self.execute_regex_method(receiver, &name, &regex_arguments)? {
                    return Ok(OperationEffect::Value(Some(value)));
                }
                let type_id = runtime::entity_type(&self.world, receiver)?;
                let target = self
                    .resolve_proc_inline_cached(type_id, &name, 0)
                    .ok_or_else(|| EcsVmError::UnknownVirtualProcedure {
                        type_id,
                        name: name.clone(),
                    })?;
                let arguments = self.materialize_call_arguments(
                    target,
                    call_arguments,
                    values,
                    &args_list.values(),
                )?;
                return Ok(OperationEffect::Call(PendingCall {
                    procedure: target,
                    arguments,
                    source: Some(receiver),
                    continuation: CallContinuation::Value { output_count: None },
                }));
            }
            Operation::Call {
                target: CallTarget::VirtualSource { name },
                arguments,
            } => {
                let receiver = source.ok_or(EcsVmError::ExpectedEntity)?;
                let type_id = runtime::entity_type(&self.world, receiver)?;
                let name = self
                    .module
                    .strings
                    .get(*name as usize)
                    .cloned()
                    .unwrap_or_default();
                let target = self
                    .resolve_proc_inline_cached(type_id, &name, 0)
                    .ok_or_else(|| EcsVmError::UnknownVirtualProcedure {
                        type_id,
                        name: name.clone(),
                    })?;
                let arguments = self.materialize_call_arguments(
                    target,
                    arguments,
                    values,
                    &args_list.values(),
                )?;
                return Ok(OperationEffect::Call(PendingCall {
                    procedure: target,
                    arguments,
                    source: Some(receiver),
                    continuation: CallContinuation::Value { output_count: None },
                }));
            }
            Operation::Call {
                target: CallTarget::Parent { name },
                arguments,
            } => {
                let source = source.ok_or(EcsVmError::ExpectedEntity)?;
                let type_id = runtime::entity_type(&self.world, source)?;
                let name = self
                    .module
                    .strings
                    .get(*name as usize)
                    .cloned()
                    .unwrap_or_default();
                // Procedure ownership metadata will eventually provide the exact
                // override ordinal; generated tables can identify the current
                // proc and return its immediate parent at index one.
                let resolved = if name == "<init>" {
                    self.runtime
                        .resolve_parent_initializer(type_id, procedure_id)
                } else {
                    self.runtime
                        .resolve_parent_proc(type_id, procedure_id, &name)
                };
                let Some(target) = resolved else {
                    return Ok(OperationEffect::Value(Some(DmValue::Null)));
                };
                let arguments = self.materialize_call_arguments(
                    target,
                    arguments,
                    values,
                    &args_list.values(),
                )?;
                return Ok(OperationEffect::Call(PendingCall {
                    procedure: target,
                    arguments,
                    source: Some(source),
                    continuation: CallContinuation::Value { output_count: None },
                }));
            }
            Operation::Call {
                target: CallTarget::StatementPair { source, procedure },
                arguments,
            } => {
                let source_value = get(source)?;
                let procedure_value = get(procedure)?;
                match source_value {
                    DmValue::Entity(source) => {
                        let target = match procedure_value {
                            DmValue::Procedure(target) => target,
                            DmValue::String(name) => {
                                let type_id = self
                                    .world
                                    .get::<DmIdentity>(source)
                                    .ok_or(EcsVmError::InvalidEntity(source))?
                                    .type_id;
                                self.resolve_proc_inline_cached(type_id, &name, 0)
                                    .ok_or_else(|| {
                                        EcsVmError::Unsupported(format!(
                                            "unknown dynamic procedure {name:?} on type {type_id}"
                                        ))
                                    })?
                            }
                            value => {
                                return Err(EcsVmError::Unsupported(format!(
                                    "object call has non-procedure target {value:?}"
                                )));
                            }
                        };
                        let arguments = self.materialize_call_arguments(
                            target,
                            arguments,
                            values,
                            &args_list.values(),
                        )?;
                        return Ok(OperationEffect::Call(PendingCall {
                            procedure: target,
                            arguments,
                            source: Some(source),
                            continuation: CallContinuation::Value { output_count: None },
                        }));
                    }
                    DmValue::String(library) => {
                        let DmValue::String(symbol) = procedure_value else {
                            return Err(EcsVmError::Unsupported(format!(
                                "external call {library} has non-string symbol {procedure_value:?}"
                            )));
                        };
                        let call_arguments = match arguments {
                            CallArguments::None => Vec::new(),
                            CallArguments::ForwardCurrent => args_list.values(),
                            CallArguments::Positional(ids) => {
                                ids.iter().map(get).collect::<Result<Vec<_>, _>>()?
                            }
                            CallArguments::Keyed(entries) => entries
                                .iter()
                                .map(|(_, value)| get(value))
                                .collect::<Result<Vec<_>, _>>()?,
                            CallArguments::ArgList(id) => match get(id)? {
                                DmValue::Null => Vec::new(),
                                DmValue::List(list) | DmValue::AssociativeList(list) => {
                                    list.values()
                                }
                                _ => return Err(EcsVmError::ExpectedList),
                            },
                        };
                        return Ok(OperationEffect::Value(Some(self.runtime.external_call(
                            &mut self.world,
                            &library,
                            &symbol,
                            call_arguments,
                        )?)));
                    }
                    value => {
                        return Err(EcsVmError::Unsupported(format!(
                            "call statement has unsupported source {value:?}"
                        )));
                    }
                }
            }
            Operation::Call {
                target: CallTarget::External { library, symbol },
                arguments,
            } => {
                let library = match get(library)? {
                    DmValue::String(value) => value,
                    value => {
                        return Err(EcsVmError::Unsupported(format!(
                            "external call has non-string library {value:?}"
                        )));
                    }
                };
                let symbol = match get(symbol)? {
                    DmValue::String(value) => value,
                    value => {
                        return Err(EcsVmError::Unsupported(format!(
                            "external call {library} has non-string symbol {value:?}"
                        )));
                    }
                };
                let call_arguments = match arguments {
                    CallArguments::None => Vec::new(),
                    CallArguments::ForwardCurrent => args_list.values(),
                    CallArguments::Positional(ids) => {
                        ids.iter().map(get).collect::<Result<Vec<_>, _>>()?
                    }
                    CallArguments::Keyed(entries) => entries
                        .iter()
                        .map(|(_, value)| get(value))
                        .collect::<Result<Vec<_>, _>>()?,
                    CallArguments::ArgList(id) => match get(id)? {
                        DmValue::Null => Vec::new(),
                        DmValue::List(list) | DmValue::AssociativeList(list) => list.values(),
                        _ => return Err(EcsVmError::ExpectedList),
                    },
                };
                return Ok(OperationEffect::Value(Some(self.runtime.external_call(
                    &mut self.world,
                    &library,
                    &symbol,
                    call_arguments,
                )?)));
            }
            Operation::Call {
                target: CallTarget::Dynamic(target),
                arguments,
            } => {
                let target_value = get(target)?;
                if let DmValue::String(library) = target_value {
                    let call_arguments = match arguments {
                        CallArguments::None => Vec::new(),
                        CallArguments::ForwardCurrent => args_list.values(),
                        CallArguments::Positional(ids) => {
                            ids.iter().map(get).collect::<Result<Vec<_>, _>>()?
                        }
                        CallArguments::Keyed(entries) => entries
                            .iter()
                            .map(|(_, value)| get(value))
                            .collect::<Result<Vec<_>, _>>()?,
                        CallArguments::ArgList(id) => match get(id)? {
                            DmValue::Null => Vec::new(),
                            DmValue::List(list) | DmValue::AssociativeList(list) => list.values(),
                            _ => return Err(EcsVmError::ExpectedList),
                        },
                    };
                    let mut call_arguments = call_arguments.into_iter();
                    let symbol = match call_arguments.next().unwrap_or(DmValue::Null) {
                        DmValue::String(symbol) => symbol,
                        value => {
                            return Err(EcsVmError::Unsupported(format!(
                                "external call {library} has non-string symbol {value:?}"
                            )));
                        }
                    };
                    return Ok(OperationEffect::Value(Some(self.runtime.external_call(
                        &mut self.world,
                        &library,
                        &symbol,
                        call_arguments.collect(),
                    )?)));
                }
                let DmValue::Procedure(target) = target_value else {
                    return Err(EcsVmError::Unsupported(format!(
                        "dynamic call target {target_value:?}"
                    )));
                };
                let arguments = self.materialize_call_arguments(
                    target,
                    arguments,
                    values,
                    &args_list.values(),
                )?;
                return Ok(OperationEffect::Call(PendingCall {
                    procedure: target,
                    arguments,
                    source,
                    continuation: CallContinuation::Value { output_count: None },
                }));
            }
            Operation::Call {
                target:
                    CallTarget::DynamicOn {
                        receiver,
                        procedure,
                    },
                arguments,
            } => {
                let DmValue::Entity(receiver) = get(receiver)? else {
                    return Err(EcsVmError::ExpectedEntity);
                };
                let DmValue::Procedure(target) = get(procedure)? else {
                    return Err(EcsVmError::ExpectedProcedure);
                };
                let arguments = self.materialize_call_arguments(
                    target,
                    arguments,
                    values,
                    &args_list.values(),
                )?;
                return Ok(OperationEffect::Call(PendingCall {
                    procedure: target,
                    arguments,
                    source: Some(receiver),
                    continuation: CallContinuation::Value { output_count: None },
                }));
            }
            Operation::Call {
                target: CallTarget::ParentCurrent,
                arguments,
            } => {
                let source = source.ok_or(EcsVmError::ExpectedEntity)?;
                let type_id = runtime::entity_type(&self.world, source)?;
                let name = self.procedure(procedure_id)?.name.clone();
                let resolved = if name == "<init>" {
                    self.runtime
                        .resolve_parent_initializer(type_id, procedure_id)
                } else {
                    self.runtime
                        .resolve_parent_proc(type_id, procedure_id, &name)
                };
                let Some(target) = resolved else {
                    return Ok(OperationEffect::Value(Some(DmValue::Null)));
                };
                let arguments = self.materialize_call_arguments(
                    target,
                    arguments,
                    values,
                    &args_list.values(),
                )?;
                return Ok(OperationEffect::Call(PendingCall {
                    procedure: target,
                    arguments,
                    source: Some(source),
                    continuation: CallContinuation::Value { output_count: None },
                }));
            }
            Operation::Call {
                target: CallTarget::CurrentSource,
                arguments,
            } => {
                let source = source.ok_or(EcsVmError::ExpectedEntity)?;
                let arguments = self.materialize_call_arguments(
                    procedure_id,
                    arguments,
                    values,
                    &args_list.values(),
                )?;
                return Ok(OperationEffect::Call(PendingCall {
                    procedure: procedure_id,
                    arguments,
                    source: Some(source),
                    continuation: CallContinuation::Value { output_count: None },
                }));
            }
            Operation::Discard { .. } => None,
            Operation::TupleElement { tuple, index } => {
                let tuple_value = get(tuple)?;
                let DmValue::Tuple(values) = tuple_value else {
                    return Err(EcsVmError::Unsupported(format!(
                        "tuple projection {index} from non-tuple {tuple_value:?}"
                    )));
                };
                Some(values.get(*index as usize).cloned().ok_or(
                    EcsVmError::InvalidTupleElement {
                        index: *index,
                        length: values.len(),
                    },
                )?)
            }
            Operation::PeekReference { reference, inputs } => {
                let OpenDreamOperand::Reference { kind, payload } = reference else {
                    return Err(EcsVmError::Unsupported(format!(
                        "peek operand is not a reference: {reference:?}"
                    )));
                };
                let input = |index: usize| {
                    inputs
                        .get(index)
                        .ok_or_else(|| {
                            EcsVmError::Unsupported(format!(
                                "reference kind {kind} is missing input {index}"
                            ))
                        })
                        .and_then(get)
                };
                Some(match *kind {
                    0 => DmValue::Null,
                    1 => source.map(DmValue::Entity).unwrap_or(DmValue::Null),
                    2 => return_value.clone(),
                    3 => usr.map(DmValue::Entity).unwrap_or(DmValue::Null),
                    4 => DmValue::List(args_list.clone()),
                    7 => {
                        let collection = input(0)?;
                        self.list_get(&collection, &input(1)?)?
                    }
                    8 => arguments
                        .get(payload.unwrap_or_default() as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidArgument(
                            payload.unwrap_or_default() as u8
                        ))?,
                    9 => locals
                        .get(payload.unwrap_or_default() as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidLocal(payload.unwrap_or_default() as u8))?,
                    10 => self
                        .world
                        .resource::<DmGlobals>()
                        .0
                        .get(payload.unwrap_or_default() as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidGlobal(payload.unwrap_or_default()))?,
                    11 => DmValue::Procedure(payload.unwrap_or_default()),
                    12 => {
                        let DmValue::Entity(entity) = input(0)? else {
                            return Err(EcsVmError::ExpectedEntity);
                        };
                        let name = self.reference_name(*payload)?;
                        self.load_field(entity, &name)?
                    }
                    13 => {
                        let entity = source.ok_or(EcsVmError::ExpectedEntity)?;
                        let name = self.reference_name(*payload)?;
                        self.load_field(entity, &name)?
                    }
                    15 => DmValue::Procedure(procedure_id),
                    other => {
                        return Err(EcsVmError::Unsupported(format!(
                            "peek reference kind {other}"
                        )));
                    }
                })
            }
        }))
    }

    fn reference_name(&self, id: Option<u32>) -> Result<String, EcsVmError> {
        let id = id.ok_or_else(|| EcsVmError::UnknownField("missing string id".into()))?;
        self.module
            .strings
            .get(id as usize)
            .cloned()
            .ok_or_else(|| EcsVmError::UnknownField(format!("string#{id}")))
    }

    fn resource_value(&self, id: u32) -> DmValue {
        self.module
            .strings
            .get(id as usize)
            .cloned()
            .map(DmValue::ResourcePath)
            .unwrap_or(DmValue::Resource(id))
    }

    fn execute_create_object(
        &mut self,
        items: Vec<DmValue>,
        argument_type: u8,
        output_count: u16,
    ) -> Result<OperationEffect, EcsVmError> {
        let finish = |result| {
            Ok(OperationEffect::Value(normalize_opendream_result(
                result,
                output_count,
            )?))
        };
        if items.len() < 2 {
            return Err(EcsVmError::Unsupported(
                "CreateObject lacks override/type values".into(),
            ));
        }
        let (arguments, tail) = items.split_at(items.len() - 2);
        let variable_overrides = match &tail[0] {
            DmValue::Null => Vec::new(),
            DmValue::String(json) => {
                let object =
                    serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(json)
                        .map_err(|error| {
                            EcsVmError::Unsupported(format!(
                                "CreateObject variable overrides are invalid JSON: {error}"
                            ))
                        })?;
                object
                    .into_iter()
                    .map(|(name, value)| Ok((name, open_dream_json_value(&value)?)))
                    .collect::<Result<Vec<_>, EcsVmError>>()?
            }
            value => {
                return Err(EcsVmError::Unsupported(format!(
                    "CreateObject variable overrides {value:?}"
                )));
            }
        };
        let type_id = match &tail[1] {
            DmValue::Type(id) => *id,
            DmValue::TypePath(path) | DmValue::String(path) => {
                match self
                    .runtime
                    .resolve_type_query(&rustydream_native_core::TypeQuery::Path(path.clone()))
                {
                    rustydream_native_core::ResolvedTypeQuery::Type(id) => id,
                    _ => {
                        return Err(EcsVmError::Unsupported(format!(
                            "CreateObject cannot resolve type path {path:?}"
                        )));
                    }
                }
            }
            value => {
                return Err(EcsVmError::Unsupported(format!(
                    "CreateObject from {value:?}"
                )));
            }
        };
        if matches!(
            self.runtime.resolve_type_query(&rustydream_native_core::TypeQuery::Path("/list".into())),
            rustydream_native_core::ResolvedTypeQuery::Type(list_type) if list_type == type_id
        ) {
            if argument_type == 2 {
                if arguments.len() % 2 != 0 {
                    return Err(EcsVmError::Unsupported(format!(
                        "keyed list construction has {} stack values",
                        arguments.len()
                    )));
                }
                let pairs = arguments
                    .chunks_exact(2)
                    .map(|pair| (pair[0].clone(), pair[1].clone()))
                    .collect();
                return finish(Some(DmValue::list_literal(pairs)));
            }
            let dimensions = arguments
                .iter()
                .map(|value| match value {
                    DmValue::Number(value)
                        if value.is_finite() && *value >= 0.0 && value.fract() == 0.0 =>
                    {
                        Ok(*value as usize)
                    }
                    DmValue::Null => Ok(0),
                    _ => Err(EcsVmError::ExpectedNumber),
                })
                .collect::<Result<Vec<_>, _>>()?;
            return finish(Some(if dimensions.is_empty() {
                DmValue::list(Vec::new())
            } else {
                multidimensional_list(&dimensions, 0)?
            }));
        }
        if matches!(
            self.runtime.resolve_type_query(&rustydream_native_core::TypeQuery::Path("/regex".into())),
            rustydream_native_core::ResolvedTypeQuery::Type(regex_type) if regex_type == type_id
        ) {
            return finish(Some(self.construct_regex(arguments)?));
        }
        let new_procedure = self.runtime.resolve_proc(type_id, "New", 0);
        let arguments = if let Some(procedure) = new_procedure {
            self.materialize_value_arguments(procedure, argument_type, arguments)?
        } else if argument_type == 2 {
            return Err(EcsVmError::Unsupported(format!(
                "named construction arguments for type {type_id} without New()"
            )));
        } else {
            arguments.to_vec()
        };
        let entity = self.allocate_for_construction(type_id, &arguments)?;
        for (name, value) in variable_overrides {
            if let Err(error) = self.store_field(entity, &name, value) {
                let _ = self.delete(entity);
                return Err(error);
            }
        }
        if self.world.get::<DmSavefile>(entity).is_some() {
            return finish(Some(DmValue::Entity(entity)));
        }
        if let Some(initializer) = self.runtime.initializer(type_id) {
            return Ok(OperationEffect::Call(PendingCall {
                procedure: initializer,
                arguments: arguments.clone(),
                source: Some(entity),
                continuation: CallContinuation::ConstructorInitializer {
                    entity,
                    arguments,
                    new_procedure,
                    output_count,
                },
            }));
        }
        if let Some(procedure) = new_procedure {
            return Ok(OperationEffect::Call(PendingCall {
                procedure,
                arguments,
                source: Some(entity),
                continuation: CallContinuation::ConstructorNew {
                    entity,
                    output_count,
                },
            }));
        }
        finish(Some(DmValue::Entity(entity)))
    }

    fn execute_opendream(
        &mut self,
        opcode: u8,
        operands: &[OpenDreamOperand],
        inputs: &[ValueId],
        output_count: u16,
        values: &ValueSlots,
        arguments: &mut [DmValue],
        source: Option<Entity>,
        usr_slot: &mut Option<Entity>,
        locals: &mut [DmValue],
        enumerators: &mut EnumeratorSlots,
        procedure_id: u32,
        return_value: &mut DmValue,
        args_list: &DmList,
    ) -> Result<OperationEffect, EcsVmError> {
        let usr = *usr_slot;
        let get = |id: &ValueId| values.get(id).cloned().ok_or(EcsVmError::MissingValue(*id));
        let finish = |result| {
            Ok(OperationEffect::Value(normalize_opendream_result(
                result,
                output_count,
            )?))
        };
        let strings = || -> Result<Vec<DmValue>, EcsVmError> {
            operands
                .iter()
                .filter_map(|operand| match operand {
                    OpenDreamOperand::String(id) => Some(
                        self.module
                            .strings
                            .get(*id as usize)
                            .cloned()
                            .map(DmValue::String)
                            .ok_or_else(|| EcsVmError::Unsupported(format!("invalid string {id}"))),
                    ),
                    _ => None,
                })
                .collect()
        };
        let floats = || {
            operands
                .iter()
                .filter_map(|operand| match operand {
                    OpenDreamOperand::Float(value) => Some(DmValue::Number(*value as f64)),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let resources = || {
            operands
                .iter()
                .filter_map(|operand| match operand {
                    OpenDreamOperand::Resource(id) => Some(self.resource_value(*id)),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        if opcode == 0x45 {
            let type_mask = operands
                .iter()
                .find_map(|operand| match operand {
                    OpenDreamOperand::Type(value) => Some(*value),
                    _ => None,
                })
                .ok_or_else(|| EcsVmError::Unsupported("Prompt has no type mask".into()))?;
            let input = |index: usize| {
                inputs
                    .get(index)
                    .map(get)
                    .transpose()
                    .map(|value| value.unwrap_or(DmValue::Null))
            };
            let candidate = input(3)?;
            let explicit_recipient = match candidate {
                DmValue::Entity(entity) => runtime::entity_type(&self.world, entity)
                    .ok()
                    .is_some_and(|type_id| {
                        ["/mob", "/client"].into_iter().any(|path| {
                            matches!(
                                self.runtime.resolve_type_query(
                                    &rustydream_native_core::TypeQuery::Path(path.into())
                                ),
                                rustydream_native_core::ResolvedTypeQuery::Type(root)
                                    if self.runtime.is_subtype(type_id, root)
                            )
                        })
                    })
                    .then_some(DmValue::Entity(entity)),
                _ => None,
            };
            let (recipient, message, title, default_value) =
                if let Some(recipient) = explicit_recipient {
                    (recipient, input(2)?, input(1)?, input(0)?)
                } else {
                    (
                        usr.map(DmValue::Entity).unwrap_or(DmValue::Null),
                        input(3)?,
                        input(2)?,
                        input(1)?,
                    )
                };
            let choices = match input(4)? {
                DmValue::List(list) | DmValue::AssociativeList(list) => Some(list),
                _ => None,
            };
            return Ok(OperationEffect::Prompt(PendingPrompt {
                recipient,
                type_mask,
                title: self.stringify(&title),
                message: self.stringify(&message),
                default_value,
                choices,
            }));
        }
        let result = match opcode {
            0x07 => {
                if !(inputs.len() == 3 || inputs.len() == 4) {
                    return Err(EcsVmError::Unsupported(format!(
                        "rgb expects 3 or 4 channels, got {}",
                        inputs.len()
                    )));
                }
                let channels = inputs
                    .iter()
                    .map(|id| match get(id)? {
                        DmValue::Number(value) if value.is_finite() => {
                            Ok(value.clamp(0.0, 255.0) as u8)
                        }
                        DmValue::Null => Ok(0),
                        _ => Err(EcsVmError::ExpectedNumber),
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let value = if channels.len() == 4 {
                    format!(
                        "#{:02X}{:02X}{:02X}{:02X}",
                        channels[0], channels[1], channels[2], channels[3]
                    )
                } else {
                    format!("#{:02X}{:02X}{:02X}", channels[0], channels[1], channels[2])
                };
                Some(DmValue::String(value))
            }
            0x01 | 0x24 | 0x2a | 0x2b | 0x40 | 0x42 | 0x81 => {
                let items = inputs.iter().map(get).collect::<Result<Vec<_>, _>>()?;
                let intersection = if opcode == 0x24 {
                    if let Some(DmValue::List(list) | DmValue::AssociativeList(list)) =
                        items.first()
                    {
                        let accepted = |value: &DmValue| match items.get(1) {
                            Some(DmValue::List(rhs) | DmValue::AssociativeList(rhs)) => {
                                rhs.values().contains(value)
                            }
                            Some(rhs) => rhs == value,
                            None => false,
                        };
                        let values: Vec<_> = list.values().into_iter().filter(accepted).collect();
                        let result = DmList::new(values.clone());
                        let associations = list.association_entries();
                        for value in values {
                            if let Some((_, associated)) =
                                associations.iter().find(|(key, _)| key == &value)
                            {
                                if !matches!(associated, DmValue::Null) {
                                    result.set(value, associated.clone())?;
                                }
                            }
                        }
                        Some(DmValue::List(result))
                    } else {
                        None
                    }
                } else {
                    None
                };
                let union = if opcode == 0x2b {
                    match (items.first(), items.get(1)) {
                        (Some(DmValue::List(lhs) | DmValue::AssociativeList(lhs)), Some(rhs)) => {
                            let result = lhs.shallow_copy();
                            result.combine(rhs)?;
                            Some(if result.association_entries().is_empty() {
                                DmValue::List(result)
                            } else {
                                DmValue::AssociativeList(result)
                            })
                        }
                        _ => None,
                    }
                } else {
                    None
                };
                if intersection.is_some() || union.is_some() {
                    intersection.or(union)
                } else {
                    let number = |index: usize| match items.get(index) {
                        Some(DmValue::Number(value)) => Ok(*value),
                        Some(DmValue::Null) => Ok(0.0),
                        _ => Err(EcsVmError::ExpectedNumber),
                    };
                    let lhs = number(0)?;
                    let rhs = number(1)?;
                    Some(DmValue::Number(match opcode {
                        0x01 => ((lhs as i32) << ((rhs as u32) & 31)) as f64,
                        0x24 => ((lhs as i32) & (rhs as i32)) as f64,
                        0x2a => ((lhs as i32) ^ (rhs as i32)) as f64,
                        0x2b => ((lhs as i32) | (rhs as i32)) as f64,
                        0x40 => ((lhs as i32) >> ((rhs as u32) & 31)) as f64,
                        0x42 => (lhs as f32).powf(rhs as f32) as f64,
                        // OpenDream pops the base after the value and performs its
                        // numeric builtins at f32 precision.
                        0x81 => (lhs as f32).log(rhs as f32) as f64,
                        _ => unreachable!(),
                    }))
                }
            }
            0x2c => {
                let value = inputs
                    .first()
                    .map(get)
                    .transpose()?
                    .unwrap_or(DmValue::Null);
                let value = match value {
                    DmValue::Number(value) => value as i32,
                    DmValue::Null => 0,
                    _ => return Err(EcsVmError::ExpectedNumber),
                };
                Some(DmValue::Number((!value) as f64))
            }
            0x2d => {
                let (kind, payload) = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::Reference { kind, payload } => Some((*kind, *payload)),
                        _ => None,
                    })
                    .ok_or_else(|| EcsVmError::Unsupported("Combine has no reference".into()))?;
                let current = match (kind, payload) {
                    (2, _) => return_value.clone(),
                    (7, _) => {
                        let collection =
                            inputs.first().map(get).transpose()?.ok_or_else(|| {
                                EcsVmError::Unsupported("Combine list input".into())
                            })?;
                        let key =
                            inputs.get(1).map(get).transpose()?.ok_or_else(|| {
                                EcsVmError::Unsupported("Combine list key".into())
                            })?;
                        self.list_get(&collection, &key)?
                    }
                    (8, Some(index)) => arguments
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidArgument(index as u8))?,
                    (9, Some(index)) => locals
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidLocal(index as u8))?,
                    (10, Some(index)) => self
                        .world
                        .resource::<DmGlobals>()
                        .0
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidGlobal(index))?,
                    (12, Some(name)) => {
                        let owner = inputs
                            .first()
                            .map(get)
                            .transpose()?
                            .unwrap_or(DmValue::Null);
                        let name = self.reference_name(Some(name))?;
                        match owner {
                            DmValue::Entity(entity) => self.load_field(entity, &name)?,
                            DmValue::List(list) | DmValue::AssociativeList(list)
                                if name == "len" =>
                            {
                                DmValue::Number(list.len() as f64)
                            }
                            _ => return Err(EcsVmError::ExpectedEntity),
                        }
                    }
                    (13, Some(name)) => {
                        let entity = source.ok_or(EcsVmError::ExpectedEntity)?;
                        self.load_field(entity, &self.reference_name(Some(name))?)?
                    }
                    other => {
                        return Err(EcsVmError::Unsupported(format!(
                            "Combine reference {other:?}"
                        )));
                    }
                };
                let rhs = inputs.last().map(get).transpose()?.unwrap_or(DmValue::Null);
                let result = match current {
                    DmValue::List(list) => {
                        list.combine(&rhs)?;
                        DmValue::List(list)
                    }
                    DmValue::AssociativeList(list) => {
                        list.combine(&rhs)?;
                        DmValue::AssociativeList(list)
                    }
                    DmValue::Null => rhs,
                    DmValue::Number(lhs) => match rhs {
                        DmValue::Number(rhs) => {
                            DmValue::Number(((lhs as i32) | (rhs as i32)) as f64)
                        }
                        DmValue::Null => DmValue::Number(lhs),
                        _ => return Err(EcsVmError::ExpectedNumber),
                    },
                    _ => {
                        return Err(EcsVmError::Unsupported(
                            "Combine requires list, null, or integer".into(),
                        ));
                    }
                };
                match (kind, payload) {
                    (2, _) => *return_value = result.clone(),
                    (7, _) => {
                        let collection =
                            inputs.first().map(get).transpose()?.ok_or_else(|| {
                                EcsVmError::Unsupported("Combine list input".into())
                            })?;
                        let key =
                            inputs.get(1).map(get).transpose()?.ok_or_else(|| {
                                EcsVmError::Unsupported("Combine list key".into())
                            })?;
                        self.list_set(&collection, key, result.clone())?;
                    }
                    (8, Some(index)) => arguments[index as usize] = result.clone(),
                    (9, Some(index)) => locals[index as usize] = result.clone(),
                    (10, Some(index)) => self.store_global(index, result.clone())?,
                    (12, Some(name)) => {
                        let DmValue::Entity(entity) = inputs
                            .first()
                            .map(get)
                            .transpose()?
                            .unwrap_or(DmValue::Null)
                        else {
                            return Err(EcsVmError::ExpectedEntity);
                        };
                        let name = self.reference_name(Some(name))?;
                        self.store_field(entity, &name, result.clone())?;
                    }
                    (13, Some(name)) => {
                        let entity = source.ok_or(EcsVmError::ExpectedEntity)?;
                        let name = self.reference_name(Some(name))?;
                        self.store_field(entity, &name, result.clone())?;
                    }
                    _ => unreachable!(),
                }
                Some(result)
            }
            0x33 => {
                let (kind, payload) = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::Reference { kind, payload } => Some((*kind, *payload)),
                        _ => None,
                    })
                    .ok_or_else(|| EcsVmError::Unsupported("Mask has no reference".into()))?;
                let current = match (kind, payload) {
                    (2, _) => return_value.clone(),
                    (7, _) => {
                        let collection = inputs
                            .first()
                            .map(get)
                            .transpose()?
                            .ok_or_else(|| EcsVmError::Unsupported("Mask list input".into()))?;
                        let key = inputs
                            .get(1)
                            .map(get)
                            .transpose()?
                            .ok_or_else(|| EcsVmError::Unsupported("Mask list key".into()))?;
                        self.list_get(&collection, &key)?
                    }
                    (8, Some(index)) => arguments
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidArgument(index as u8))?,
                    (9, Some(index)) => locals
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidLocal(index as u8))?,
                    (10, Some(index)) => self
                        .world
                        .resource::<DmGlobals>()
                        .0
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidGlobal(index))?,
                    (12, Some(name)) => {
                        let DmValue::Entity(entity) = inputs
                            .first()
                            .map(get)
                            .transpose()?
                            .unwrap_or(DmValue::Null)
                        else {
                            return Err(EcsVmError::ExpectedEntity);
                        };
                        self.load_field(entity, &self.reference_name(Some(name))?)?
                    }
                    (13, Some(name)) => {
                        let entity = source.ok_or(EcsVmError::ExpectedEntity)?;
                        self.load_field(entity, &self.reference_name(Some(name))?)?
                    }
                    other => {
                        return Err(EcsVmError::Unsupported(format!("Mask reference {other:?}")));
                    }
                };
                let rhs = inputs.last().map(get).transpose()?.unwrap_or(DmValue::Null);
                let result = match current {
                    DmValue::List(list) => {
                        list.mask(&rhs)?;
                        DmValue::List(list)
                    }
                    DmValue::AssociativeList(list) => {
                        list.mask(&rhs)?;
                        DmValue::AssociativeList(list)
                    }
                    DmValue::Number(lhs) => match rhs {
                        DmValue::Number(rhs) => {
                            DmValue::Number(((lhs as i32) & (rhs as i32)) as f64)
                        }
                        DmValue::Null => DmValue::Number(0.0),
                        _ => return Err(EcsVmError::ExpectedNumber),
                    },
                    DmValue::Null => DmValue::Null,
                    _ => {
                        return Err(EcsVmError::Unsupported(
                            "Mask requires list, null, or integer".into(),
                        ));
                    }
                };
                match (kind, payload) {
                    (2, _) => *return_value = result.clone(),
                    (7, _) => {
                        let collection = inputs
                            .first()
                            .map(get)
                            .transpose()?
                            .ok_or_else(|| EcsVmError::Unsupported("Mask list input".into()))?;
                        let key = inputs
                            .get(1)
                            .map(get)
                            .transpose()?
                            .ok_or_else(|| EcsVmError::Unsupported("Mask list key".into()))?;
                        self.list_set(&collection, key, result.clone())?;
                    }
                    (8, Some(index)) => arguments[index as usize] = result.clone(),
                    (9, Some(index)) => locals[index as usize] = result.clone(),
                    (10, Some(index)) => self.store_global(index, result.clone())?,
                    (12, Some(name)) => {
                        let DmValue::Entity(entity) = inputs
                            .first()
                            .map(get)
                            .transpose()?
                            .unwrap_or(DmValue::Null)
                        else {
                            return Err(EcsVmError::ExpectedEntity);
                        };
                        let name = self.reference_name(Some(name))?;
                        self.store_field(entity, &name, result.clone())?;
                    }
                    (13, Some(name)) => {
                        let entity = source.ok_or(EcsVmError::ExpectedEntity)?;
                        let name = self.reference_name(Some(name))?;
                        self.store_field(entity, &name, result.clone())?;
                    }
                    _ => unreachable!(),
                }
                Some(result)
            }
            0x29 | 0x6d | 0x6e => {
                let (kind, payload) = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::Reference { kind, payload } => Some((*kind, *payload)),
                        _ => None,
                    })
                    .ok_or_else(|| {
                        EcsVmError::Unsupported("bitwise assignment has no reference".into())
                    })?;
                let current = match (kind, payload) {
                    (2, _) => return_value.clone(),
                    (7, _) => {
                        let collection = inputs.first().map(get).transpose()?.ok_or_else(|| {
                            EcsVmError::Unsupported("Remove list collection input".into())
                        })?;
                        let key = inputs.get(1).map(get).transpose()?.ok_or_else(|| {
                            EcsVmError::Unsupported("Remove list key input".into())
                        })?;
                        self.list_get(&collection, &key)?
                    }
                    (8, Some(index)) => arguments
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidArgument(index as u8))?,
                    (9, Some(index)) => locals
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidLocal(index as u8))?,
                    (10, Some(index)) => self
                        .world
                        .resource::<DmGlobals>()
                        .0
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidGlobal(index))?,
                    (12, Some(name)) => {
                        let DmValue::Entity(entity) = inputs
                            .first()
                            .map(get)
                            .transpose()?
                            .unwrap_or(DmValue::Null)
                        else {
                            return Err(EcsVmError::ExpectedEntity);
                        };
                        self.load_field(entity, &self.reference_name(Some(name))?)?
                    }
                    (13, Some(name)) => {
                        let entity = source.ok_or(EcsVmError::ExpectedEntity)?;
                        self.load_field(entity, &self.reference_name(Some(name))?)?
                    }
                    other => {
                        return Err(EcsVmError::Unsupported(format!(
                            "bitwise assignment reference {other:?}"
                        )));
                    }
                };
                let rhs_value = inputs.last().map(get).transpose()?.unwrap_or(DmValue::Null);
                let result = if opcode == 0x29
                    && let DmValue::List(lhs) | DmValue::AssociativeList(lhs) = &current
                {
                    let rhs_values = match &rhs_value {
                        DmValue::List(rhs) | DmValue::AssociativeList(rhs) => rhs.values(),
                        value => vec![value.clone()],
                    };
                    let lhs_values = lhs.values();
                    let mut values = lhs_values
                        .iter()
                        .filter(|value| !rhs_values.contains(value))
                        .cloned()
                        .collect::<Vec<_>>();
                    values.extend(
                        rhs_values
                            .iter()
                            .filter(|value| !lhs_values.contains(value))
                            .cloned(),
                    );
                    let list = DmList::new(values.clone());
                    let lhs_associations = lhs.association_entries();
                    let rhs_associations = match &rhs_value {
                        DmValue::List(rhs) | DmValue::AssociativeList(rhs) => {
                            rhs.association_entries()
                        }
                        _ => Vec::new(),
                    };
                    for value in values {
                        if let Some((_, associated)) = lhs_associations
                            .iter()
                            .chain(rhs_associations.iter())
                            .find(|(key, _)| key == &value)
                            && !matches!(associated, DmValue::Null)
                        {
                            list.set(value, associated.clone())?;
                        }
                    }
                    if list.association_entries().is_empty() {
                        DmValue::List(list)
                    } else {
                        DmValue::AssociativeList(list)
                    }
                } else {
                    let number = |value: DmValue| match value {
                        DmValue::Number(value) => Ok(value as i32),
                        DmValue::Null => Ok(0),
                        _ => Err(EcsVmError::ExpectedNumber),
                    };
                    let lhs = number(current)?;
                    let rhs = number(rhs_value)?;
                    DmValue::Number(match opcode {
                        0x29 => lhs ^ rhs,
                        0x6d => lhs.wrapping_shl((rhs as u32) & 31),
                        0x6e => lhs.wrapping_shr((rhs as u32) & 31),
                        _ => unreachable!(),
                    } as f64)
                };
                match (kind, payload) {
                    (2, _) => *return_value = result.clone(),
                    (7, _) => {
                        let collection = inputs.first().map(get).transpose()?.ok_or_else(|| {
                            EcsVmError::Unsupported("Remove list collection input".into())
                        })?;
                        let key = inputs.get(1).map(get).transpose()?.ok_or_else(|| {
                            EcsVmError::Unsupported("Remove list key input".into())
                        })?;
                        self.list_set(&collection, key, result.clone())?;
                    }
                    (8, Some(index)) => arguments[index as usize] = result.clone(),
                    (9, Some(index)) => locals[index as usize] = result.clone(),
                    (10, Some(index)) => self.store_global(index, result.clone())?,
                    (12, Some(name)) => {
                        let DmValue::Entity(entity) = inputs
                            .first()
                            .map(get)
                            .transpose()?
                            .unwrap_or(DmValue::Null)
                        else {
                            return Err(EcsVmError::ExpectedEntity);
                        };
                        self.store_field(
                            entity,
                            &self.reference_name(Some(name))?,
                            result.clone(),
                        )?;
                    }
                    (13, Some(name)) => {
                        let entity = source.ok_or(EcsVmError::ExpectedEntity)?;
                        self.store_field(
                            entity,
                            &self.reference_name(Some(name))?,
                            result.clone(),
                        )?;
                    }
                    _ => unreachable!(),
                }
                Some(result)
            }
            0x69 => {
                let owner = inputs
                    .first()
                    .map(get)
                    .transpose()?
                    .unwrap_or(DmValue::Null);
                let key = inputs.get(1).map(get).transpose()?.unwrap_or(DmValue::Null);
                let value = match owner {
                    DmValue::List(list) | DmValue::AssociativeList(list) => list.get(&key),
                    DmValue::String(text) | DmValue::TypePath(text) => {
                        let index = match key {
                            DmValue::Number(value)
                                if value.is_finite() && value.fract() == 0.0 && value >= 1.0 =>
                            {
                                value as usize
                            }
                            _ => 0,
                        };
                        if index == 0 {
                            DmValue::Null
                        } else {
                            text.chars()
                                .nth(index - 1)
                                .map(|character| DmValue::String(character.to_string()))
                                .unwrap_or(DmValue::Null)
                        }
                    }
                    DmValue::Null => DmValue::Null,
                    other => {
                        return Err(EcsVmError::Unsupported(format!(
                            "DereferenceIndex on {other:?}"
                        )));
                    }
                };
                Some(value)
            }
            0x7f => {
                // OpenDream's ArcTan2 reads both operands through
                // UnsafeGetValueAsFloat: null (and other non-numeric tagged
                // values) contributes a zero payload instead of raising a
                // type error. Keep the operand order aligned with the MIR VM.
                let number = |value: DmValue| match value {
                    DmValue::Number(value) => value as f32,
                    _ => 0.0,
                };
                let lhs = inputs
                    .first()
                    .map(get)
                    .transpose()?
                    .map(number)
                    .unwrap_or(0.0);
                let rhs = inputs
                    .get(1)
                    .map(get)
                    .transpose()?
                    .map(number)
                    .unwrap_or(0.0);
                Some(DmValue::Number(lhs.atan2(rhs).to_degrees() as f64))
            }
            0x56 | 0x57 | 0x62 | 0x63 => {
                let (kind, payload) = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::Reference { kind, payload } => Some((*kind, *payload)),
                        _ => None,
                    })
                    .ok_or_else(|| EcsVmError::Unsupported("increment has no reference".into()))?;
                let previous = match (kind, payload) {
                    (2, _) => return_value.clone(),
                    (7, _) => {
                        let collection = inputs.first().map(get).transpose()?.ok_or_else(|| {
                            EcsVmError::Unsupported("increment list input".into())
                        })?;
                        let key =
                            inputs.get(1).map(get).transpose()?.ok_or_else(|| {
                                EcsVmError::Unsupported("increment list key".into())
                            })?;
                        self.list_get(&collection, &key)?
                    }
                    (8, Some(index)) => arguments
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidArgument(index as u8))?,
                    (9, Some(index)) => locals
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidLocal(index as u8))?,
                    (10, Some(index)) => self
                        .world
                        .resource::<DmGlobals>()
                        .0
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidGlobal(index))?,
                    (12, Some(name)) => {
                        let owner = inputs
                            .first()
                            .map(get)
                            .transpose()?
                            .unwrap_or(DmValue::Null);
                        let name = self.reference_name(Some(name))?;
                        match owner {
                            DmValue::Entity(entity) => self.load_field(entity, &name)?,
                            DmValue::List(list) | DmValue::AssociativeList(list)
                                if name == "len" =>
                            {
                                DmValue::Number(list.len() as f64)
                            }
                            _ => return Err(EcsVmError::ExpectedEntity),
                        }
                    }
                    (13, Some(name)) => {
                        let entity = source.ok_or(EcsVmError::ExpectedEntity)?;
                        self.load_field(entity, &self.reference_name(Some(name))?)?
                    }
                    other => {
                        return Err(EcsVmError::Unsupported(format!(
                            "increment reference {other:?}"
                        )));
                    }
                };
                let numeric = match previous {
                    DmValue::Number(value) => value,
                    _ => 0.0,
                };
                let next = DmValue::Number(
                    numeric
                        + if matches!(opcode, 0x56 | 0x62) {
                            1.0
                        } else {
                            -1.0
                        },
                );
                match (kind, payload) {
                    (2, _) => *return_value = next.clone(),
                    (7, _) => {
                        let collection = inputs.first().map(get).transpose()?.ok_or_else(|| {
                            EcsVmError::Unsupported("increment list input".into())
                        })?;
                        let key =
                            inputs.get(1).map(get).transpose()?.ok_or_else(|| {
                                EcsVmError::Unsupported("increment list key".into())
                            })?;
                        self.list_set(&collection, key, next.clone())?;
                    }
                    (8, Some(index)) => arguments[index as usize] = next.clone(),
                    (9, Some(index)) => locals[index as usize] = next.clone(),
                    (10, Some(index)) => self.store_global(index, next.clone())?,
                    (12, Some(name)) => {
                        let owner = inputs
                            .first()
                            .map(get)
                            .transpose()?
                            .unwrap_or(DmValue::Null);
                        let name = self.reference_name(Some(name))?;
                        match owner {
                            DmValue::Entity(entity) => {
                                self.store_field(entity, &name, next.clone())?
                            }
                            DmValue::List(list) | DmValue::AssociativeList(list)
                                if name == "len" =>
                            {
                                let DmValue::Number(length) = &next else {
                                    unreachable!("increment result is numeric")
                                };
                                if !length.is_finite() || *length < 0.0 || *length > 16_777_216.0 {
                                    return Err(EcsVmError::Unsupported(format!(
                                        "invalid list length {length}"
                                    )));
                                }
                                list.set_len(*length as usize);
                            }
                            _ => return Err(EcsVmError::ExpectedEntity),
                        }
                    }
                    (13, Some(name)) => {
                        let entity = source.ok_or(EcsVmError::ExpectedEntity)?;
                        self.store_field(entity, &self.reference_name(Some(name))?, next.clone())?;
                    }
                    _ => unreachable!(),
                }
                Some(if matches!(opcode, 0x56 | 0x57) {
                    previous
                } else {
                    next
                })
            }
            0x36 => {
                let needle = inputs
                    .first()
                    .map(get)
                    .transpose()?
                    .unwrap_or(DmValue::Null);
                let collection = inputs.get(1).map(get).transpose()?.unwrap_or(DmValue::Null);
                let contains = self.value_is_in(&needle, &collection)?;
                Some(DmValue::Number(contains as u8 as f64))
            }
            0x47 => {
                let owner = inputs
                    .first()
                    .map(get)
                    .transpose()?
                    .unwrap_or(DmValue::Null);
                let name = inputs.get(1).map(get).transpose()?.unwrap_or(DmValue::Null);
                let DmValue::String(name) = name else {
                    return Err(EcsVmError::UnknownField("initial() field name".into()));
                };
                let type_id = match owner {
                    DmValue::Type(type_id) => type_id,
                    DmValue::Entity(entity) => runtime::entity_type(&self.world, entity)?,
                    DmValue::Null => source
                        .map(|entity| runtime::entity_type(&self.world, entity))
                        .transpose()?
                        .ok_or(EcsVmError::ExpectedEntity)?,
                    other => {
                        return Err(EcsVmError::Unsupported(format!(
                            "initial({other:?}.{name}) requires an object or type path"
                        )));
                    }
                };
                Some(
                    self.runtime
                        .initial_field(type_id, &name)
                        .unwrap_or(DmValue::Null),
                )
            }
            0x48 | 0x49 => {
                let value = inputs
                    .first()
                    .map(get)
                    .transpose()?
                    .unwrap_or(DmValue::Null);
                let expected = inputs.get(1).map(get).transpose()?.unwrap_or(DmValue::Null);
                let expected = match expected {
                    DmValue::Type(type_id) => Some(type_id),
                    DmValue::Entity(entity) => Some(runtime::entity_type(&self.world, entity)?),
                    _ => None,
                };
                let matches = expected
                    .map(|expected| self.value_is_subtype(&value, expected))
                    .transpose()?
                    .unwrap_or(false);
                Some(if opcode == 0x48 {
                    if matches { value } else { DmValue::Null }
                } else {
                    DmValue::Number(matches as u8 as f64)
                })
            }
            0x4d => {
                let target = inputs
                    .first()
                    .map(get)
                    .transpose()?
                    .unwrap_or(DmValue::Null);
                let value = inputs.get(1).map(get).transpose()?.unwrap_or(DmValue::Null);
                self.perform_output(target, value)?;
                None
            }
            0x4a => {
                let coordinate = |value: DmValue| -> Option<u32> {
                    let DmValue::Number(value) = value else {
                        return None;
                    };
                    if !value.is_finite() {
                        return None;
                    }
                    let value = value.trunc();
                    (value >= 1.0 && value <= f64::from(u32::MAX)).then_some(value as u32)
                };
                let x = inputs.first().map(get).transpose()?.and_then(coordinate);
                let y = inputs.get(1).map(get).transpose()?.and_then(coordinate);
                let z = inputs.get(2).map(get).transpose()?.and_then(coordinate);
                Some(match (x, y, z) {
                    (Some(x), Some(y), Some(z)) => self
                        .locate_turf(x, y, z)
                        .map(DmValue::Entity)
                        .unwrap_or(DmValue::Null),
                    _ => DmValue::Null,
                })
            }
            0x4b => {
                let value = inputs
                    .first()
                    .map(get)
                    .transpose()?
                    .unwrap_or(DmValue::Null);
                let container = inputs.get(1).map(get).transpose()?.unwrap_or(DmValue::Null);
                let container_values = |vm: &Self, container: &DmValue| -> Option<Vec<DmValue>> {
                    match container {
                        DmValue::List(list) | DmValue::AssociativeList(list) => Some(list.values()),
                        DmValue::Entity(entity) if Some(*entity) == vm.dm_world => None,
                        DmValue::Entity(entity) => vm
                            .load_field(*entity, "contents")
                            .ok()
                            .and_then(|contents| match contents {
                                DmValue::List(list) | DmValue::AssociativeList(list) => {
                                    Some(list.values())
                                }
                                _ => None,
                            }),
                        _ => Some(Vec::new()),
                    }
                };
                let found = match value {
                    DmValue::String(reference) => reference
                        .strip_prefix("0x")
                        .and_then(|digits| u64::from_str_radix(digits, 16).ok())
                        .map(Entity::from_bits)
                        .filter(|entity| self.world.get_entity(*entity).is_ok())
                        .filter(|entity| {
                            container_values(self, &container)
                                .is_none_or(|values| values.contains(&DmValue::Entity(*entity)))
                        })
                        .map(DmValue::Entity)
                        .unwrap_or(DmValue::Null),
                    DmValue::Type(type_id) => {
                        let candidates = container_values(self, &container);
                        let candidate = if let Some(values) = candidates {
                            values.into_iter().find_map(|value| match value {
                                DmValue::Entity(entity)
                                    if self.world.get::<DmIdentity>(entity).is_some_and(
                                        |identity| {
                                            self.runtime.is_subtype(identity.type_id, type_id)
                                        },
                                    ) =>
                                {
                                    Some(entity)
                                }
                                _ => None,
                            })
                        } else {
                            self.world
                                .query::<(Entity, &DmIdentity)>()
                                .iter(&self.world)
                                .find_map(|(entity, identity)| {
                                    self.runtime
                                        .is_subtype(identity.type_id, type_id)
                                        .then_some(entity)
                                })
                        };
                        candidate.map(DmValue::Entity).unwrap_or(DmValue::Null)
                    }
                    _ => DmValue::Null,
                };
                Some(found)
            }
            0x4e => {
                let (kind, payload) = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::Reference { kind, payload } => Some((*kind, *payload)),
                        _ => None,
                    })
                    .ok_or_else(|| {
                        EcsVmError::Unsupported("OutputReference has no reference".into())
                    })?;
                let value = inputs.last().map(get).transpose()?.unwrap_or(DmValue::Null);
                if kind == 7 {
                    let collection = inputs.first().map(get).transpose()?.ok_or_else(|| {
                        EcsVmError::Unsupported("OutputReference list input".into())
                    })?;
                    let key = inputs.get(1).map(get).transpose()?.ok_or_else(|| {
                        EcsVmError::Unsupported("OutputReference list key".into())
                    })?;
                    if matches!(collection, DmValue::Entity(entity) if self.world.get::<DmSavefile>(entity).is_some())
                    {
                        self.list_set(&collection, key, value)?;
                        return finish(None);
                    }
                }
                let target = match (kind, payload) {
                    (0, _) => DmValue::Null,
                    (3, _) => usr.map(DmValue::Entity).unwrap_or(DmValue::Null),
                    (1, _) => source.map(DmValue::Entity).unwrap_or(DmValue::Null),
                    (2, _) => return_value.clone(),
                    (4, _) => DmValue::List(args_list.clone()),
                    (5, _) => self.dm_world.map(DmValue::Entity).unwrap_or(DmValue::Null),
                    (7, _) => {
                        let collection = inputs.first().map(get).transpose()?.ok_or_else(|| {
                            EcsVmError::Unsupported("OutputReference list input".into())
                        })?;
                        let key = inputs.get(1).map(get).transpose()?.ok_or_else(|| {
                            EcsVmError::Unsupported("OutputReference list key".into())
                        })?;
                        self.list_get(&collection, &key)?
                    }
                    (8, Some(index)) => arguments
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidArgument(index as u8))?,
                    (9, Some(index)) => locals
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidLocal(index as u8))?,
                    (10, Some(index)) => self
                        .world
                        .resource::<DmGlobals>()
                        .0
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidGlobal(index))?,
                    (12, Some(name)) => {
                        let DmValue::Entity(entity) = inputs
                            .first()
                            .map(get)
                            .transpose()?
                            .unwrap_or(DmValue::Null)
                        else {
                            return Err(EcsVmError::ExpectedEntity);
                        };
                        self.load_field(entity, &self.reference_name(Some(name))?)?
                    }
                    (13, Some(name)) => {
                        let entity = source.ok_or(EcsVmError::ExpectedEntity)?;
                        self.load_field(entity, &self.reference_name(Some(name))?)?
                    }
                    other => {
                        return Err(EcsVmError::Unsupported(format!(
                            "OutputReference reference {other:?}"
                        )));
                    }
                };
                self.perform_output(target, value)?;
                None
            }
            0x54 => {
                self.random_state = self.random_state.wrapping_add(0x9e37_79b9_7f4a_7c15);
                let mut random = self.random_state;
                random = (random ^ (random >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
                random = (random ^ (random >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
                random ^= random >> 31;
                if inputs.len() == 1 {
                    let choice = get(&inputs[0])?;
                    if let DmValue::List(list) | DmValue::AssociativeList(list) = choice {
                        let length = list.len();
                        if length == 0 {
                            return Err(EcsVmError::Unsupported("pick() from empty list".into()));
                        }
                        Some(list.get(&DmValue::Number(((random as usize) % length + 1) as f64)))
                    } else {
                        Some(choice)
                    }
                } else {
                    let choices = inputs.iter().map(get).collect::<Result<Vec<_>, _>>()?;
                    if choices.is_empty() {
                        return Err(EcsVmError::Unsupported("pick() from empty list".into()));
                    }
                    Some(choices[(random as usize) % choices.len()].clone())
                }
            }
            0x55 => {
                let items = inputs.iter().map(get).collect::<Result<Vec<_>, _>>()?;
                if items.len() % 2 != 0 {
                    return Err(EcsVmError::Unsupported(
                        "weighted pick has an incomplete weight/value pair".into(),
                    ));
                }
                let mut weighted = Vec::with_capacity(items.len() / 2);
                let mut total = 0.0f64;
                for pair in items.chunks_exact(2) {
                    let weight = match pair[0] {
                        DmValue::Number(value) => value,
                        _ => 100.0,
                    };
                    total += weight;
                    weighted.push((total, pair[1].clone()));
                }
                self.random_state = self.random_state.wrapping_add(0x9e37_79b9_7f4a_7c15);
                let mut random = self.random_state;
                random = (random ^ (random >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
                random = (random ^ (random >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
                random ^= random >> 31;
                let pick = (random as f64) / (u64::MAX as f64) * total;
                Some(
                    weighted
                        .into_iter()
                        .find_map(|(cumulative, value)| (pick < cumulative).then_some(value))
                        .unwrap_or(DmValue::Null),
                )
            }
            0x52 => {
                let chance = match inputs
                    .first()
                    .map(get)
                    .transpose()?
                    .unwrap_or(DmValue::Null)
                {
                    DmValue::Number(value) => value,
                    DmValue::Null => 0.0,
                    _ => return Err(EcsVmError::ExpectedNumber),
                };
                if chance <= 0.0 {
                    Some(DmValue::Number(0.0))
                } else if chance >= 100.0 {
                    Some(DmValue::Number(1.0))
                } else {
                    self.random_state = self.random_state.wrapping_add(0x9e37_79b9_7f4a_7c15);
                    let mut random = self.random_state;
                    random = (random ^ (random >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
                    random = (random ^ (random >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
                    random ^= random >> 31;
                    let sample = (random as f64) / (u64::MAX as f64) * 100.0;
                    Some(DmValue::Number((sample < chance) as u8 as f64))
                }
            }
            0x5f => Some(DmValue::AssociativeList(self.global_vars.clone())),
            0x6a => {
                let name = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::String(id) => Some(*id),
                        _ => None,
                    })
                    .ok_or_else(|| EcsVmError::Unsupported("DereferenceCall has no name".into()))?;
                let name = self.reference_name(Some(name))?;
                let owner = inputs
                    .first()
                    .map(get)
                    .transpose()?
                    .unwrap_or(DmValue::Null);
                match (owner, name.as_str()) {
                    (DmValue::List(list), "Copy") | (DmValue::AssociativeList(list), "Copy")
                        if list.object_entity().is_some() =>
                    {
                        let entity = list.object_entity().unwrap();
                        let entries = list
                            .values()
                            .into_iter()
                            .filter_map(|key| {
                                let DmValue::String(name) = &key else {
                                    return None;
                                };
                                self.load_field(entity, name).ok().map(|value| (key, value))
                            })
                            .collect();
                        Some(DmValue::associative_list(entries))
                    }
                    (DmValue::List(list), "Copy") => Some(DmValue::List(list.shallow_copy())),
                    (DmValue::AssociativeList(list), "Copy") => {
                        Some(DmValue::AssociativeList(list.shallow_copy()))
                    }
                    (DmValue::List(list), "Cut") | (DmValue::AssociativeList(list), "Cut") => {
                        let index = |offset: usize, default: usize| -> Result<usize, EcsVmError> {
                            match inputs
                                .get(offset)
                                .map(get)
                                .transpose()?
                                .unwrap_or(DmValue::Null)
                            {
                                DmValue::Number(value) if value.is_finite() && value >= 0.0 => {
                                    Ok(value as usize)
                                }
                                DmValue::Null => Ok(default),
                                _ => Err(EcsVmError::ExpectedNumber),
                            }
                        };
                        let start = index(1, 1)?;
                        let end = index(2, 0)?;
                        list.cut(start, end);
                        Some(DmValue::Null)
                    }
                    (DmValue::List(list), "Insert")
                    | (DmValue::AssociativeList(list), "Insert") => {
                        let mut index =
                            match inputs.get(1).map(get).transpose()?.unwrap_or(DmValue::Null) {
                                DmValue::Number(value) if value.is_finite() => {
                                    if value <= 0.0 {
                                        list.len() + 1
                                    } else {
                                        value as usize
                                    }
                                }
                                _ => return Err(EcsVmError::ExpectedNumber),
                            };
                        if inputs.len() < 3 {
                            return Err(EcsVmError::Unsupported(
                                "list.Insert requires a value".into(),
                            ));
                        }
                        for input in inputs.iter().skip(2) {
                            let item = get(input)?;
                            let values = match item {
                                DmValue::List(other) | DmValue::AssociativeList(other) => {
                                    other.values()
                                }
                                item => vec![item],
                            };
                            for value in values {
                                list.insert(index, value);
                                index += 1;
                            }
                        }
                        Some(DmValue::Number(index as f64))
                    }
                    (DmValue::List(list), "Swap") | (DmValue::AssociativeList(list), "Swap") => {
                        let index = |offset: usize| match inputs
                            .get(offset)
                            .map(get)
                            .transpose()?
                            .unwrap_or(DmValue::Null)
                        {
                            DmValue::Number(value) if value.is_finite() && value >= 1.0 => {
                                Ok(value as usize)
                            }
                            _ => Err(EcsVmError::ExpectedNumber),
                        };
                        list.swap(index(1)?, index(2)?)?;
                        Some(DmValue::Null)
                    }
                    (DmValue::List(list), "Add") | (DmValue::AssociativeList(list), "Add") => {
                        for input in inputs.iter().skip(1) {
                            let item = get(input)?;
                            let values = match item {
                                DmValue::List(other) | DmValue::AssociativeList(other) => {
                                    other.values()
                                }
                                item => vec![item],
                            };
                            for value in values {
                                list.push(value)?;
                            }
                        }
                        Some(DmValue::Null)
                    }
                    (DmValue::List(list), "Remove")
                    | (DmValue::AssociativeList(list), "Remove") => {
                        let mut removed = false;
                        for input in inputs.iter().skip(1) {
                            removed |= list.remove(&get(input)?);
                        }
                        Some(DmValue::Number(removed as u8 as f64))
                    }
                    (DmValue::List(list), "Find") | (DmValue::AssociativeList(list), "Find") => {
                        let needle = inputs.get(1).map(get).transpose()?.unwrap_or(DmValue::Null);
                        let index = |offset: usize, default: usize| match inputs
                            .get(offset)
                            .map(get)
                            .transpose()?
                            .unwrap_or(DmValue::Null)
                        {
                            DmValue::Number(value) if value.is_finite() && value >= 0.0 => {
                                Ok(value as usize)
                            }
                            DmValue::Null => Ok(default),
                            _ => Err(EcsVmError::ExpectedNumber),
                        };
                        Some(DmValue::Number(
                            list.find(&needle, index(2, 1)?, index(3, 0)?) as f64,
                        ))
                    }
                    (DmValue::Entity(entity), name) => {
                        if self.world.get::<DmSavefile>(entity).is_some() && name == "Flush" {
                            self.flush_savefile(entity)?;
                            return finish(Some(DmValue::Null));
                        }
                        if self.world.get::<NativeMatrix>(entity).is_some() {
                            let call_arguments = inputs
                                .iter()
                                .skip(1)
                                .map(get)
                                .collect::<Result<Vec<_>, _>>()?;
                            let number = |index: usize, default: f64| match call_arguments
                                .get(index)
                                .cloned()
                                .unwrap_or(DmValue::Null)
                            {
                                DmValue::Number(value) => Ok(value),
                                DmValue::Null => Ok(default),
                                _ => Err(EcsVmError::ExpectedNumber),
                            };
                            match name {
                                "Scale" => {
                                    let x = number(0, 0.0)?;
                                    let y = number(1, x)?;
                                    self.world
                                        .get_mut::<NativeMatrix>(entity)
                                        .unwrap()
                                        .scale(x, y);
                                    return finish(Some(DmValue::Entity(entity)));
                                }
                                "Translate" => {
                                    let x = number(0, 0.0)?;
                                    let y = number(1, x)?;
                                    self.world
                                        .get_mut::<NativeMatrix>(entity)
                                        .unwrap()
                                        .translate(x, y);
                                    return finish(Some(DmValue::Entity(entity)));
                                }
                                "Turn" => {
                                    let angle = number(0, 0.0)?;
                                    self.world
                                        .get_mut::<NativeMatrix>(entity)
                                        .unwrap()
                                        .turn(angle);
                                    return finish(Some(DmValue::Entity(entity)));
                                }
                                "Multiply" => {
                                    match call_arguments.first().cloned().unwrap_or(DmValue::Null) {
                                        DmValue::Entity(rhs) => {
                                            let rhs = self
                                                .world
                                                .get::<NativeMatrix>(rhs)
                                                .cloned()
                                                .ok_or(EcsVmError::InvalidEntity(rhs))?;
                                            self.world
                                                .get_mut::<NativeMatrix>(entity)
                                                .unwrap()
                                                .multiply(&rhs);
                                        }
                                        DmValue::Number(scale) => self
                                            .world
                                            .get_mut::<NativeMatrix>(entity)
                                            .unwrap()
                                            .scale(scale, scale),
                                        DmValue::Null => {}
                                        _ => self
                                            .world
                                            .get_mut::<NativeMatrix>(entity)
                                            .unwrap()
                                            .scale(0.0, 0.0),
                                    }
                                    return finish(Some(DmValue::Entity(entity)));
                                }
                                _ => {}
                            }
                        }
                        let type_id = runtime::entity_type(&self.world, entity)?;
                        let target = self
                            .resolve_proc_inline_cached(type_id, name, 0)
                            .ok_or_else(|| EcsVmError::UnknownVirtualProcedure {
                                type_id,
                                name: name.to_owned(),
                            })?;
                        let call_arguments = inputs
                            .iter()
                            .skip(1)
                            .map(get)
                            .collect::<Result<Vec<_>, _>>()?;
                        return Ok(OperationEffect::Call(PendingCall {
                            procedure: target,
                            arguments: call_arguments,
                            source: Some(entity),
                            continuation: CallContinuation::Value {
                                output_count: Some(output_count),
                            },
                        }));
                    }
                    (owner, name) => {
                        return Err(EcsVmError::Unsupported(format!(
                            "procedure {procedure_id} DereferenceCall {name} on {owner:?}"
                        )));
                    }
                }
            }
            // Exception regions and their unwind targets are reconstructed into
            // `BasicBlock::exception` by MIR lowering. These bytecode markers
            // therefore have no remaining runtime stack effect.
            0x6f | 0x70 | 0x71 => None,
            0x06 => {
                let (kind, payload) = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::Reference { kind, payload } => Some((*kind, *payload)),
                        _ => None,
                    })
                    .ok_or_else(|| {
                        EcsVmError::Unsupported("PushReferenceValue has no reference".into())
                    })?;
                Some(match (kind, payload) {
                    (0, _) => DmValue::Null,
                    (1, _) => source.map(DmValue::Entity).unwrap_or(DmValue::Null),
                    (2, _) => return_value.clone(),
                    (3, _) => usr.map(DmValue::Entity).unwrap_or(DmValue::Null),
                    (4, _) => DmValue::List(args_list.clone()),
                    (5, _) => self.dm_world.map(DmValue::Entity).ok_or_else(|| {
                        EcsVmError::Unsupported(
                            "world reference before singleton allocation".into(),
                        )
                    })?,
                    (7, _) => {
                        let collection = inputs.first().map(get).transpose()?.ok_or_else(|| {
                            EcsVmError::Unsupported("list reference input".into())
                        })?;
                        let key =
                            inputs.get(1).map(get).transpose()?.ok_or_else(|| {
                                EcsVmError::Unsupported("list reference key".into())
                            })?;
                        self.list_get(&collection, &key)?
                    }
                    (8, Some(index)) => arguments
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidArgument(index as u8))?,
                    (9, Some(index)) => locals
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidLocal(index as u8))?,
                    (10, Some(index)) => self
                        .world
                        .resource::<DmGlobals>()
                        .0
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidGlobal(index))?,
                    (11, Some(index)) => DmValue::Procedure(index),
                    (12, Some(name)) => {
                        let DmValue::Entity(entity) = inputs
                            .first()
                            .map(get)
                            .transpose()?
                            .unwrap_or(DmValue::Null)
                        else {
                            return Err(EcsVmError::ExpectedEntity);
                        };
                        let name = self.reference_name(Some(name))?;
                        self.dereference_expression_field(entity, &name)?
                    }
                    (13, Some(name)) => {
                        let entity = source.ok_or(EcsVmError::ExpectedEntity)?;
                        let name = self.reference_name(Some(name))?;
                        self.dereference_expression_field(entity, &name)?
                    }
                    other => {
                        return Err(EcsVmError::Unsupported(format!(
                            "PushReferenceValue reference {other:?}"
                        )));
                    }
                })
            }
            0x0a => {
                let (kind, payload) = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::Reference { kind, payload } => Some((*kind, *payload)),
                        _ => None,
                    })
                    .ok_or_else(|| EcsVmError::Unsupported("Call has no reference".into()))?;
                let call_arguments = inputs.iter().map(get).collect::<Result<Vec<_>, _>>()?;
                let target = match (kind, payload) {
                    (6, _) => {
                        let source = source.ok_or(EcsVmError::ExpectedEntity)?;
                        let type_id = runtime::entity_type(&self.world, source)?;
                        let name = self.procedure(procedure_id)?.name.clone();
                        let resolved = if name == "<init>" {
                            self.runtime
                                .resolve_parent_initializer(type_id, procedure_id)
                        } else {
                            self.runtime
                                .resolve_parent_proc(type_id, procedure_id, &name)
                        };
                        if name == "<init>" && resolved.is_none() {
                            return finish(Some(DmValue::Null));
                        }
                        resolved.ok_or_else(|| EcsVmError::UnknownParentProcedure {
                            procedure: procedure_id,
                            name,
                        })?
                    }
                    (11, Some(procedure)) => procedure,
                    (14, Some(name)) => {
                        let receiver = source.ok_or(EcsVmError::ExpectedEntity)?;
                        let type_id = runtime::entity_type(&self.world, receiver)?;
                        let name = self.reference_name(Some(name))?;
                        self.resolve_proc_inline_cached(type_id, &name, 0)
                            .ok_or_else(|| EcsVmError::UnknownVirtualProcedure { type_id, name })?
                    }
                    other => {
                        return Err(EcsVmError::Unsupported(format!("Call reference {other:?}")));
                    }
                };
                return Ok(OperationEffect::Call(PendingCall {
                    procedure: target,
                    arguments: call_arguments,
                    source,
                    continuation: CallContinuation::Value {
                        output_count: Some(output_count),
                    },
                }));
            }
            0x21 => Some(resources().into_iter().next().unwrap_or(DmValue::Null)),
            0x23 => {
                let items = inputs.iter().map(get).collect::<Result<Vec<_>, _>>()?;
                let (callee, call_arguments) = items.split_last().ok_or_else(|| {
                    EcsVmError::Unsupported("CallStatement has no callable".into())
                })?;
                let DmValue::Procedure(target) = callee else {
                    return Err(EcsVmError::ExpectedProcedure);
                };
                return Ok(OperationEffect::Call(PendingCall {
                    procedure: *target,
                    arguments: call_arguments.to_vec(),
                    source,
                    continuation: CallContinuation::Value {
                        output_count: Some(output_count),
                    },
                }));
            }
            0x26 => Some(
                operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::Procedure(id) => Some(DmValue::Procedure(*id)),
                        _ => None,
                    })
                    .ok_or_else(|| EcsVmError::Unsupported("PushProc has no procedure".into()))?,
            ),
            0x2e => {
                let items = inputs.iter().map(get).collect::<Result<Vec<_>, _>>()?;
                if items.len() < 2 {
                    return Err(EcsVmError::Unsupported(
                        "CreateObject lacks override/type values".into(),
                    ));
                }
                let (arguments, tail) = items.split_at(items.len() - 2);
                let variable_overrides = match &tail[0] {
                    DmValue::Null => Vec::new(),
                    DmValue::String(json) => {
                        let object = serde_json::from_str::<
                            serde_json::Map<String, serde_json::Value>,
                        >(json)
                        .map_err(|error| {
                            EcsVmError::Unsupported(format!(
                                "CreateObject variable overrides are invalid JSON: {error}"
                            ))
                        })?;
                        object
                            .into_iter()
                            .map(|(name, value)| Ok((name, open_dream_json_value(&value)?)))
                            .collect::<Result<Vec<_>, EcsVmError>>()?
                    }
                    value => {
                        return Err(EcsVmError::Unsupported(format!(
                            "CreateObject variable overrides {value:?}"
                        )));
                    }
                };
                let type_id = match &tail[1] {
                    DmValue::Type(id) => *id,
                    DmValue::TypePath(path) | DmValue::String(path) => match self
                        .runtime
                        .resolve_type_query(&rustydream_native_core::TypeQuery::Path(path.clone()))
                    {
                        rustydream_native_core::ResolvedTypeQuery::Type(id) => id,
                        _ => {
                            return Err(EcsVmError::Unsupported(format!(
                                "CreateObject cannot resolve type path {path:?}"
                            )));
                        }
                    },
                    value => {
                        return Err(EcsVmError::Unsupported(format!(
                            "CreateObject from {value:?}"
                        )));
                    }
                };
                let argument_type = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::ArgumentType(value) => Some(*value),
                        _ => None,
                    })
                    .unwrap_or(0);
                if matches!(
                    self.runtime.resolve_type_query(&rustydream_native_core::TypeQuery::Path("/list".into())),
                    rustydream_native_core::ResolvedTypeQuery::Type(list_type) if list_type == type_id
                ) {
                    if argument_type == 2 {
                        if arguments.len() % 2 != 0 {
                            return Err(EcsVmError::Unsupported(format!(
                                "keyed list construction has {} stack values",
                                arguments.len()
                            )));
                        }
                        let pairs = arguments
                            .chunks_exact(2)
                            .map(|pair| (pair[0].clone(), pair[1].clone()))
                            .collect();
                        return finish(Some(DmValue::list_literal(pairs)));
                    }
                    let dimensions = arguments
                        .iter()
                        .map(|value| match value {
                            DmValue::Number(value)
                                if value.is_finite() && *value >= 0.0 && value.fract() == 0.0 =>
                            {
                                Ok(*value as usize)
                            }
                            DmValue::Null => Ok(0),
                            _ => Err(EcsVmError::ExpectedNumber),
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    return finish(Some(if dimensions.is_empty() {
                        DmValue::list(Vec::new())
                    } else {
                        multidimensional_list(&dimensions, 0)?
                    }));
                }
                if matches!(
                    self.runtime.resolve_type_query(&rustydream_native_core::TypeQuery::Path("/regex".into())),
                    rustydream_native_core::ResolvedTypeQuery::Type(regex_type) if regex_type == type_id
                ) {
                    return finish(Some(self.construct_regex(arguments)?));
                }
                let new_procedure = self.runtime.resolve_proc(type_id, "New", 0);
                let arguments = if let Some(procedure) = new_procedure {
                    self.materialize_value_arguments(procedure, argument_type, arguments)?
                } else if argument_type == 2 {
                    return Err(EcsVmError::Unsupported(format!(
                        "named construction arguments for type {type_id} without New()"
                    )));
                } else {
                    arguments.to_vec()
                };
                let entity = self.allocate_for_construction(type_id, &arguments)?;
                for (name, value) in variable_overrides {
                    if let Err(error) = self.store_field(entity, &name, value) {
                        let _ = self.delete(entity);
                        return Err(error);
                    }
                }
                // `/savefile` is a host object in BYOND/OpenDream. Its first
                // two constructor arguments are consumed by host Initialize
                // and ordinary DM `New` is deliberately not invoked.
                if self.world.get::<DmSavefile>(entity).is_some() {
                    return finish(Some(DmValue::Entity(entity)));
                }
                if let Some(initializer) = self.runtime.initializer(type_id) {
                    return Ok(OperationEffect::Call(PendingCall {
                        procedure: initializer,
                        arguments: arguments.clone(),
                        source: Some(entity),
                        continuation: CallContinuation::ConstructorInitializer {
                            entity,
                            arguments,
                            new_procedure,
                            output_count,
                        },
                    }));
                }
                if let Some(procedure) = new_procedure {
                    return Ok(OperationEffect::Call(PendingCall {
                        procedure,
                        arguments,
                        source: Some(entity),
                        continuation: CallContinuation::ConstructorNew {
                            entity,
                            output_count,
                        },
                    }));
                }
                Some(DmValue::Entity(entity))
            }
            0x30 => {
                let dimensions = inputs
                    .iter()
                    .map(get)
                    .map(|value| match value? {
                        DmValue::Number(value)
                            if value.is_finite()
                                && value >= 0.0
                                && value.fract() == 0.0
                                && value <= 1_000_000.0 =>
                        {
                            Ok(value as usize)
                        }
                        value => Err(EcsVmError::Unsupported(format!(
                            "invalid multidimensional list size {value:?}"
                        ))),
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Some(multidimensional_list(&dimensions, 0)?)
            }
            0x5d => {
                let id = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::Enumerator(id) => Some(*id),
                        _ => None,
                    })
                    .ok_or_else(|| EcsVmError::Unsupported("type enumerator has no id".into()))?;
                let requested = inputs
                    .first()
                    .map(get)
                    .transpose()?
                    .unwrap_or(DmValue::Null);
                let expected = match requested {
                    DmValue::Type(id) => id,
                    DmValue::TypePath(path) | DmValue::String(path) => match self
                        .runtime
                        .resolve_type_query(&rustydream_native_core::TypeQuery::Path(path.clone()))
                    {
                        rustydream_native_core::ResolvedTypeQuery::Type(id) => id,
                        _ => {
                            return Err(EcsVmError::Unsupported(format!(
                                "type enumerator cannot resolve {path:?}"
                            )));
                        }
                    },
                    value => {
                        return Err(EcsVmError::Unsupported(format!(
                            "type enumerator expected a type, received {value:?}"
                        )));
                    }
                };
                let items = self
                    .world
                    .query::<(Entity, &DmIdentity)>()
                    .iter(&self.world)
                    .filter(|(_, identity)| self.runtime.is_subtype(identity.type_id, expected))
                    .map(|(entity, _)| DmValue::Entity(entity))
                    .collect();
                enumerators.insert(id, (items, 0));
                None
            }
            0x3a | 0x41 => {
                let id = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::Enumerator(id) => Some(*id),
                        _ => None,
                    })
                    .ok_or_else(|| EcsVmError::Unsupported("list enumerator has no id".into()))?;
                let value = inputs
                    .first()
                    .map(get)
                    .transpose()?
                    .unwrap_or(DmValue::Null);
                let type_filter = if opcode == 0x41 {
                    Some(
                        operands
                            .iter()
                            .find_map(|operand| match operand {
                                OpenDreamOperand::Filter(id) => Some(*id),
                                _ => None,
                            })
                            .ok_or_else(|| {
                                EcsVmError::Unsupported(
                                    "filtered list enumerator has no type filter".into(),
                                )
                            })?,
                    )
                } else {
                    None
                };
                let mut items = match value {
                    // DM has one list kind: an ordinary `list()` can acquire
                    // associations later through `list[key] = value`.  Keep
                    // both the key and its current associated value in the
                    // enumerator snapshot regardless of the Rust value tag.
                    // Plain Enumerate unwraps the key below, while
                    // EnumerateAssoc consumes both tuple elements.
                    DmValue::List(list) | DmValue::AssociativeList(list) => list
                        .values()
                        .into_iter()
                        .map(|key| DmValue::Tuple(vec![key.clone(), list.get(&key)]))
                        .collect(),
                    DmValue::Entity(entity) if self.dm_world == Some(entity) => {
                        // `world` is a special enumerable in DM: it yields all
                        // live atoms, not the fields or contents of the world
                        // datum. OpenDream intentionally lowers
                        // `for(var/atom/A in world)` through the same list
                        // enumerator opcode used for ordinary collections.
                        match self.atom_type {
                            Some(atom_type) => self
                                .world
                                .query::<(Entity, &DmIdentity)>()
                                .iter(&self.world)
                                .filter(|(entity, identity)| {
                                    self.runtime.is_subtype(identity.type_id, atom_type)
                                        && self
                                            .world
                                            .get::<map_loader::AreaCells>(*entity)
                                            .is_none_or(|cells| !cells.0.is_empty())
                                        && type_filter.is_none_or(|filter| {
                                            self.runtime.is_subtype(identity.type_id, filter)
                                        })
                                })
                                .map(|(entity, _)| {
                                    let value = DmValue::Entity(entity);
                                    DmValue::Tuple(vec![value, DmValue::Null])
                                })
                                .collect(),
                            None => Vec::new(),
                        }
                    }
                    DmValue::Entity(entity) => self
                        .world
                        .get::<map_loader::DmContents>(entity)
                        .map(|contents| {
                            contents
                                .0
                                .iter()
                                .copied()
                                .filter(|entity| {
                                    type_filter.is_none_or(|filter| {
                                        runtime::entity_type(&self.world, *entity).is_ok_and(
                                            |type_id| self.runtime.is_subtype(type_id, filter),
                                        )
                                    })
                                })
                                .map(|entity| {
                                    DmValue::Tuple(vec![DmValue::Entity(entity), DmValue::Null])
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                    _ => Vec::new(),
                };
                if let Some(filter) = type_filter {
                    items.retain(|item| {
                        let candidate = match item {
                            DmValue::Tuple(pair) => pair.first(),
                            item => Some(item),
                        };
                        candidate.is_some_and(|candidate| {
                            let DmValue::Entity(entity) = candidate else {
                                return false;
                            };
                            runtime::entity_type(&self.world, *entity)
                                .is_ok_and(|type_id| self.runtime.is_subtype(type_id, filter))
                        })
                    });
                }
                enumerators.insert(id, (items, 0));
                None
            }
            0x3c => {
                if let Some(id) = operands.iter().find_map(|operand| match operand {
                    OpenDreamOperand::Enumerator(id) => Some(*id),
                    _ => None,
                }) {
                    enumerators.remove(&id);
                }
                None
            }
            opcode @ (0x0b | 0x17 | 0x39) => {
                let (kind, payload) = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::Reference { kind, payload } => Some((*kind, *payload)),
                        _ => None,
                    })
                    .ok_or_else(|| {
                        EcsVmError::Unsupported(format!(
                            "compound opcode 0x{opcode:02x} has no reference"
                        ))
                    })?;
                let reference_inputs = match kind {
                    7 => 2,
                    12 => 1,
                    _ => 0,
                };
                let rhs = inputs
                    .get(reference_inputs)
                    .map(get)
                    .transpose()?
                    .unwrap_or(DmValue::Null);
                let current = match (kind, payload) {
                    (2, _) => return_value.clone(),
                    (7, _) => {
                        let collection = inputs
                            .first()
                            .map(get)
                            .transpose()?
                            .unwrap_or(DmValue::Null);
                        let key = inputs.get(1).map(get).transpose()?.unwrap_or(DmValue::Null);
                        self.list_get(&collection, &key)?
                    }
                    (8, Some(index)) => arguments
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidArgument(index as u8))?,
                    (9, Some(index)) => locals
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidLocal(index as u8))?,
                    (10, Some(index)) => self
                        .world
                        .resource::<DmGlobals>()
                        .0
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidGlobal(index))?,
                    (12, Some(name)) => {
                        let DmValue::Entity(entity) = inputs
                            .first()
                            .map(get)
                            .transpose()?
                            .unwrap_or(DmValue::Null)
                        else {
                            return Err(EcsVmError::ExpectedEntity);
                        };
                        self.load_field(entity, &self.reference_name(Some(name))?)?
                    }
                    (13, Some(name)) => {
                        let entity = source.ok_or(EcsVmError::ExpectedEntity)?;
                        self.load_field(entity, &self.reference_name(Some(name))?)?
                    }
                    reference => {
                        return Err(EcsVmError::Unsupported(format!(
                            "compound opcode 0x{opcode:02x} reference {reference:?}"
                        )));
                    }
                };
                let operation = match opcode {
                    0x0b => BinaryOperation::Multiply,
                    0x17 => BinaryOperation::Divide,
                    0x39 => BinaryOperation::Modulus,
                    _ => unreachable!(),
                };
                let result = binary(operation, current, rhs)?;
                match (kind, payload) {
                    (2, _) => *return_value = result.clone(),
                    (7, _) => {
                        let collection = inputs
                            .first()
                            .map(get)
                            .transpose()?
                            .unwrap_or(DmValue::Null);
                        let key = inputs.get(1).map(get).transpose()?.unwrap_or(DmValue::Null);
                        self.list_set(&collection, key, result.clone())?;
                    }
                    (8, Some(index)) => arguments[index as usize] = result.clone(),
                    (9, Some(index)) => locals[index as usize] = result.clone(),
                    (10, Some(index)) => {
                        self.store_global(index, result.clone())?;
                    }
                    (12, Some(name)) => {
                        let DmValue::Entity(entity) = inputs
                            .first()
                            .map(get)
                            .transpose()?
                            .unwrap_or(DmValue::Null)
                        else {
                            return Err(EcsVmError::ExpectedEntity);
                        };
                        self.store_field(
                            entity,
                            &self.reference_name(Some(name))?,
                            result.clone(),
                        )?;
                    }
                    (13, Some(name)) => {
                        let entity = source.ok_or(EcsVmError::ExpectedEntity)?;
                        self.store_field(
                            entity,
                            &self.reference_name(Some(name))?,
                            result.clone(),
                        )?;
                    }
                    _ => unreachable!(),
                }
                Some(result)
            }
            0x75 => {
                let value = inputs
                    .first()
                    .map(get)
                    .transpose()?
                    .unwrap_or(DmValue::Null);
                let direction = match inputs.get(1).map(get).transpose()?.unwrap_or(DmValue::Null) {
                    DmValue::Number(value) if value.is_finite() => value as i32,
                    DmValue::Null => 0,
                    value => {
                        return Err(EcsVmError::Unsupported(format!(
                            "get_step direction is not numeric: {value:?}"
                        )));
                    }
                };
                Some(self.get_step(value, direction)?)
            }
            0x77 => {
                let from = inputs
                    .first()
                    .map(get)
                    .transpose()?
                    .unwrap_or(DmValue::Null);
                let to = inputs.get(1).map(get).transpose()?.unwrap_or(DmValue::Null);
                Some(self.get_dir(from, to)?)
            }
            0x68 => {
                let owner = inputs
                    .first()
                    .map(get)
                    .transpose()?
                    .unwrap_or(DmValue::Null);
                let name = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::String(id) => {
                            self.module.strings.get(*id as usize).cloned()
                        }
                        _ => None,
                    })
                    .ok_or_else(|| EcsVmError::UnknownField("dereference string".into()))?;
                Some(match owner {
                    DmValue::Entity(entity) => self.dereference_expression_field(entity, &name)?,
                    DmValue::Type(type_id) if name == "type" => DmValue::Type(type_id),
                    DmValue::Type(type_id) if name == "parent_type" => self
                        .runtime
                        .parent_type_id(type_id)
                        .map(DmValue::Type)
                        .unwrap_or(DmValue::Null),
                    DmValue::Type(type_id) => self
                        .runtime
                        .initial_field(type_id, &name)
                        .unwrap_or(DmValue::Null),
                    DmValue::List(list) | DmValue::AssociativeList(list) if name == "len" => {
                        DmValue::Number(list.len() as f64)
                    }
                    DmValue::Procedure(procedure) => self
                        .runtime
                        .procedure_field(procedure, &name)
                        .ok_or_else(|| {
                            EcsVmError::Unsupported(format!(
                                "unknown procedure field `{name}` on procedure {procedure}"
                            ))
                        })?,
                    DmValue::Null => DmValue::Null,
                    value => {
                        return Err(EcsVmError::Unsupported(format!(
                            "DereferenceField {name} on {value:?}"
                        )));
                    }
                })
            }
            0x88 => Some(DmValue::Tuple(floats())),
            0x87 => {
                let input_values = inputs.iter().map(get).collect::<Result<Vec<_>, _>>()?;
                let mut cursor = 0usize;
                let mut result = Vec::new();
                for operand in operands {
                    let OpenDreamOperand::Reference { kind, payload } = operand else {
                        continue;
                    };
                    result.push(match (*kind, *payload) {
                        (0, _) => DmValue::Null,
                        (3, _) => usr.map(DmValue::Entity).unwrap_or(DmValue::Null),
                        (1, _) => source.map(DmValue::Entity).unwrap_or(DmValue::Null),
                        (2, _) => return_value.clone(),
                        (4, _) => DmValue::List(args_list.clone()),
                        (5, _) => self.dm_world.map(DmValue::Entity).ok_or_else(|| {
                            EcsVmError::Unsupported(
                                "world reference before singleton allocation".into(),
                            )
                        })?,
                        (7, _) => {
                            let collection = input_values.get(cursor).ok_or_else(|| {
                                EcsVmError::Unsupported("PushNRefs list input".into())
                            })?;
                            let key = input_values.get(cursor + 1).ok_or_else(|| {
                                EcsVmError::Unsupported("PushNRefs list key".into())
                            })?;
                            cursor += 2;
                            list_reference(collection)?.get(key)
                        }
                        (8, Some(index)) => arguments
                            .get(index as usize)
                            .cloned()
                            .ok_or(EcsVmError::InvalidArgument(index as u8))?,
                        (9, Some(index)) => locals
                            .get(index as usize)
                            .cloned()
                            .ok_or(EcsVmError::InvalidLocal(index as u8))?,
                        (10, Some(index)) => self
                            .world
                            .resource::<DmGlobals>()
                            .0
                            .get(index as usize)
                            .cloned()
                            .ok_or(EcsVmError::InvalidGlobal(index))?,
                        (11, Some(index)) => DmValue::Procedure(index),
                        (12, Some(name)) => {
                            let DmValue::Entity(entity) =
                                input_values.get(cursor).cloned().unwrap_or(DmValue::Null)
                            else {
                                return Err(EcsVmError::ExpectedEntity);
                            };
                            cursor += 1;
                            let name = self.reference_name(Some(name))?;
                            self.load_field(entity, &name)?
                        }
                        (13, Some(name)) => {
                            let entity = source.ok_or(EcsVmError::ExpectedEntity)?;
                            let name = self.reference_name(Some(name))?;
                            self.load_field(entity, &name)?
                        }
                        other => {
                            return Err(EcsVmError::Unsupported(format!(
                                "PushNRefs reference {other:?}"
                            )));
                        }
                    });
                }
                Some(DmValue::Tuple(result))
            }
            0x89 => Some(DmValue::Tuple(resources())),
            0x91 => {
                let mut items = Vec::new();
                for operand in operands {
                    let OpenDreamOperand::Reference { kind, payload } = operand else {
                        continue;
                    };
                    items.push(match (*kind, *payload) {
                        (0, _) => DmValue::Null,
                        (3, _) => usr.map(DmValue::Entity).unwrap_or(DmValue::Null),
                        (1, _) => source.map(DmValue::Entity).unwrap_or(DmValue::Null),
                        (2, _) => return_value.clone(),
                        (4, _) => DmValue::List(args_list.clone()),
                        (5, _) => self.dm_world.map(DmValue::Entity).unwrap_or(DmValue::Null),
                        (8, Some(index)) => arguments
                            .get(index as usize)
                            .cloned()
                            .ok_or(EcsVmError::InvalidArgument(index as u8))?,
                        (9, Some(index)) => locals
                            .get(index as usize)
                            .cloned()
                            .ok_or(EcsVmError::InvalidLocal(index as u8))?,
                        (10, Some(index)) => self
                            .world
                            .resource::<DmGlobals>()
                            .0
                            .get(index as usize)
                            .cloned()
                            .ok_or(EcsVmError::InvalidGlobal(index))?,
                        (11, Some(index)) => DmValue::Procedure(index),
                        (13, Some(name)) => {
                            let entity = source.ok_or(EcsVmError::ExpectedEntity)?;
                            self.load_field(entity, &self.reference_name(Some(name))?)?
                        }
                        other => {
                            return Err(EcsVmError::Unsupported(format!(
                                "CreateListNRefs reference {other:?}"
                            )));
                        }
                    });
                }
                Some(DmValue::list(items))
            }
            0x8a => {
                let mut tuple = strings()?;
                tuple.extend(floats());
                Some(DmValue::Tuple(tuple))
            }
            0x8c => Some(DmValue::Tuple(strings()?)),
            0x8e => {
                let string_values = strings()?;
                let float_values = floats();
                let mut tuple = Vec::with_capacity(string_values.len() + float_values.len());
                for index in 0..string_values.len().max(float_values.len()) {
                    if let Some(value) = string_values.get(index) {
                        tuple.push(value.clone());
                    }
                    if let Some(value) = float_values.get(index) {
                        tuple.push(value.clone());
                    }
                }
                Some(DmValue::Tuple(tuple))
            }
            0x8f => Some(DmValue::list(floats())),
            0x90 => Some(DmValue::list(strings()?)),
            0x92 => Some(DmValue::list(resources())),
            0x99 => {
                let (kind, payload) = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::Reference { kind, payload } => Some((*kind, *payload)),
                        _ => None,
                    })
                    .ok_or_else(|| {
                        EcsVmError::Unsupported("IndexRefWithString has no reference".into())
                    })?;
                let collection = match (kind, payload) {
                    (0, _) => DmValue::Null,
                    (1, _) => source.map(DmValue::Entity).unwrap_or(DmValue::Null),
                    (2, _) => return_value.clone(),
                    (4, _) => DmValue::List(args_list.clone()),
                    (5, _) => self.dm_world.map(DmValue::Entity).unwrap_or(DmValue::Null),
                    (8, Some(index)) => arguments
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidArgument(index as u8))?,
                    (9, Some(index)) => locals
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidLocal(index as u8))?,
                    (10, Some(index)) => self
                        .world
                        .resource::<DmGlobals>()
                        .0
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidGlobal(index))?,
                    (11, Some(index)) => DmValue::Procedure(index),
                    (12, Some(name)) => {
                        let DmValue::Entity(entity) = inputs
                            .first()
                            .map(get)
                            .transpose()?
                            .unwrap_or(DmValue::Null)
                        else {
                            return Err(EcsVmError::ExpectedEntity);
                        };
                        self.load_field(entity, &self.reference_name(Some(name))?)?
                    }
                    (13, Some(name)) => {
                        let entity = source.ok_or(EcsVmError::ExpectedEntity)?;
                        self.load_field(entity, &self.reference_name(Some(name))?)?
                    }
                    (15, _) => DmValue::Procedure(procedure_id),
                    other => {
                        return Err(EcsVmError::Unsupported(format!(
                            "IndexRefWithString reference {other:?}"
                        )));
                    }
                };
                let key = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::String(id) => self.module.strings.get(*id as usize),
                        _ => None,
                    })
                    .cloned()
                    .ok_or_else(|| {
                        EcsVmError::Unsupported("IndexRefWithString has no string index".into())
                    })?;
                Some(self.list_get(&collection, &DmValue::String(key))?)
            }
            0x95 => {
                let expected = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::Type(id) => Some(*id),
                        _ => None,
                    })
                    .ok_or_else(|| EcsVmError::Unsupported("IsTypeDirect has no type".into()))?;
                let value = inputs
                    .first()
                    .map(get)
                    .transpose()?
                    .unwrap_or(DmValue::Null);
                let matches = self.value_is_subtype(&value, expected)?;
                Some(DmValue::Number(matches as u8 as f64))
            }
            0x9c => {
                let input_values = inputs.iter().map(get).collect::<Result<Vec<_>, _>>()?;
                let target_index = usize::from(input_values.len() > 1);
                let target = match input_values.get(target_index) {
                    Some(DmValue::Entity(target)) => *target,
                    Some(DmValue::Null) | None => return finish(Some(DmValue::Null)),
                    Some(value) => {
                        return Err(EcsVmError::Unsupported(format!(
                            "animate() target is not an object: {value:?}"
                        )));
                    }
                };
                let mut duration = 0u64;
                let mut properties = BTreeMap::new();
                for pair in input_values[target_index + 1..].chunks_exact(2) {
                    let DmValue::String(name) = &pair[0] else {
                        return Err(EcsVmError::Unsupported(format!(
                            "animate() named argument is not text: {:?}",
                            pair[0]
                        )));
                    };
                    if name == "time" {
                        duration = match pair[1] {
                            DmValue::Number(value) if value.is_finite() && value > 0.0 => {
                                value.ceil() as u64
                            }
                            _ => 0,
                        };
                    } else if !matches!(name.as_str(), "delay" | "loop" | "flags" | "easing") {
                        properties.insert(name.clone(), pair[1].clone());
                    }
                }
                if duration == 0 {
                    for (name, value) in properties {
                        self.store_field(target, &name, value)?;
                    }
                } else if !properties.is_empty() {
                    let end_tick = self.world.resource::<DmClock>().0.saturating_add(duration);
                    self.world
                        .entity_mut(target)
                        .entry::<DmAnimationQueue>()
                        .or_default()
                        .into_mut()
                        .frames
                        .push(DmAnimationFrame {
                            end_tick,
                            properties,
                        });
                    self.animated_entities.insert(target);
                }
                Some(DmValue::Null)
            }
            0x1c => {
                let references = operands
                    .iter()
                    .filter_map(|operand| match operand {
                        OpenDreamOperand::Reference { kind, payload } => Some((*kind, *payload)),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                let [left, right] = references.as_slice() else {
                    return Err(EcsVmError::Unsupported(format!(
                        "Input expects two references, got {}",
                        references.len()
                    )));
                };
                let cost = |reference: &(u8, Option<u32>)| match reference.0 {
                    7 => 2,
                    12 => 1,
                    _ => 0,
                };
                let left_cost = cost(left);
                let right_cost = cost(right);
                if inputs.len() != left_cost + right_cost {
                    return Err(EcsVmError::Unsupported(format!(
                        "Input reference stack mismatch: expected {}, got {}",
                        left_cost + right_cost,
                        inputs.len()
                    )));
                }
                let (left_inputs, right_inputs) = inputs.split_at(left_cost);
                let input_value = |ids: &[ValueId], index: usize| {
                    ids.get(index)
                        .ok_or_else(|| {
                            EcsVmError::Unsupported("Input reference value missing".into())
                        })
                        .and_then(get)
                };

                let result = match *left {
                    (7, _) => {
                        let collection = input_value(left_inputs, 0)?;
                        let key = input_value(left_inputs, 1)?;
                        let DmValue::Entity(entity) = collection else {
                            return Err(EcsVmError::Unsupported(
                                "Input is implemented only for savefile list indexes".into(),
                            ));
                        };
                        if self.world.get::<DmSavefile>(entity).is_none() {
                            return Err(EcsVmError::Unsupported(
                                "Input is implemented only for savefile list indexes".into(),
                            ));
                        }
                        self.savefile_read_index(entity, &key)?
                    }
                    (8, Some(index)) => {
                        let value = arguments
                            .get(index as usize)
                            .cloned()
                            .ok_or(EcsVmError::InvalidArgument(index as u8))?;
                        let DmValue::Entity(entity) = value else {
                            return Err(EcsVmError::ExpectedEntity);
                        };
                        self.savefile_input_current(entity)?
                    }
                    (9, Some(index)) => {
                        let value = locals
                            .get(index as usize)
                            .cloned()
                            .ok_or(EcsVmError::InvalidLocal(index as u8))?;
                        let DmValue::Entity(entity) = value else {
                            return Err(EcsVmError::ExpectedEntity);
                        };
                        self.savefile_input_current(entity)?
                    }
                    (10, Some(index)) => {
                        let value = self
                            .world
                            .resource::<DmGlobals>()
                            .0
                            .get(index as usize)
                            .cloned()
                            .ok_or(EcsVmError::InvalidGlobal(index))?;
                        let DmValue::Entity(entity) = value else {
                            return Err(EcsVmError::ExpectedEntity);
                        };
                        self.savefile_input_current(entity)?
                    }
                    (12, Some(name)) => {
                        let DmValue::Entity(owner) = input_value(left_inputs, 0)? else {
                            return Err(EcsVmError::ExpectedEntity);
                        };
                        let value = self.load_field(owner, &self.reference_name(Some(name))?)?;
                        let DmValue::Entity(entity) = value else {
                            return Err(EcsVmError::ExpectedEntity);
                        };
                        self.savefile_input_current(entity)?
                    }
                    (13, Some(name)) => {
                        let owner = source.ok_or(EcsVmError::ExpectedEntity)?;
                        let value = self.load_field(owner, &self.reference_name(Some(name))?)?;
                        let DmValue::Entity(entity) = value else {
                            return Err(EcsVmError::ExpectedEntity);
                        };
                        self.savefile_input_current(entity)?
                    }
                    other => {
                        return Err(EcsVmError::Unsupported(format!(
                            "Input left reference {other:?}"
                        )));
                    }
                };

                match *right {
                    (2, _) => *return_value = result,
                    (7, _) => {
                        let collection = input_value(right_inputs, 0)?;
                        let key = input_value(right_inputs, 1)?;
                        self.list_set(&collection, key, result)?;
                    }
                    (8, Some(index)) => {
                        *arguments
                            .get_mut(index as usize)
                            .ok_or(EcsVmError::InvalidArgument(index as u8))? = result;
                    }
                    (9, Some(index)) => {
                        *locals
                            .get_mut(index as usize)
                            .ok_or(EcsVmError::InvalidLocal(index as u8))? = result;
                    }
                    (10, Some(index)) => {
                        self.store_global(index, result)?;
                    }
                    (12, Some(name)) => {
                        let DmValue::Entity(owner) = input_value(right_inputs, 0)? else {
                            return Err(EcsVmError::ExpectedEntity);
                        };
                        self.store_field(owner, &self.reference_name(Some(name))?, result)?;
                    }
                    (13, Some(name)) => {
                        let owner = source.ok_or(EcsVmError::ExpectedEntity)?;
                        self.store_field(owner, &self.reference_name(Some(name))?, result)?;
                    }
                    other => {
                        return Err(EcsVmError::Unsupported(format!(
                            "Input right reference {other:?}"
                        )));
                    }
                }
                None
            }
            0x1e | 0x0d => {
                let items = inputs.iter().map(get).collect::<Result<Vec<_>, _>>()?;
                let pairs = items
                    .chunks_exact(2)
                    .map(|pair| (pair[0].clone(), pair[1].clone()))
                    .collect();
                Some(DmValue::list_literal(pairs))
            }
            0x1b => {
                let id = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::Enumerator(id) => Some(*id),
                        _ => None,
                    })
                    .ok_or_else(|| EcsVmError::Unsupported("range enumerator has no id".into()))?;
                let number = |index: usize| match inputs
                    .get(index)
                    .map(get)
                    .transpose()?
                    .unwrap_or(DmValue::Null)
                {
                    DmValue::Number(value) if value.is_finite() => Ok(value),
                    _ => Err(EcsVmError::ExpectedNumber),
                };
                let start = number(0)?;
                let end = number(1)?;
                let step = number(2)?;
                if step == 0.0 {
                    return Err(EcsVmError::Unsupported(
                        "range enumerator step is zero".into(),
                    ));
                }
                let mut items = Vec::new();
                let mut value = start;
                while if step > 0.0 {
                    value <= end
                } else {
                    value >= end
                } {
                    if items.len() >= 16_777_216 {
                        return Err(EcsVmError::BudgetExhausted);
                    }
                    items.push(DmValue::Number(value));
                    value += step;
                }
                enumerators.insert(id, (items, 0));
                None
            }
            0x1f => {
                let (kind, payload) = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::Reference { kind, payload } => Some((*kind, *payload)),
                        _ => None,
                    })
                    .ok_or_else(|| EcsVmError::Unsupported("Remove has no reference".into()))?;
                let current = match (kind, payload) {
                    (2, _) => return_value.clone(),
                    (7, _) => {
                        let collection = inputs.first().map(get).transpose()?.ok_or_else(|| {
                            EcsVmError::Unsupported("Remove list collection input".into())
                        })?;
                        let key = inputs.get(1).map(get).transpose()?.ok_or_else(|| {
                            EcsVmError::Unsupported("Remove list key input".into())
                        })?;
                        self.list_get(&collection, &key)?
                    }
                    (8, Some(index)) => arguments
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidArgument(index as u8))?,
                    (9, Some(index)) => locals
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidLocal(index as u8))?,
                    (10, Some(index)) => self
                        .world
                        .resource::<DmGlobals>()
                        .0
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidGlobal(index))?,
                    (12, Some(name)) => {
                        let DmValue::Entity(entity) = inputs
                            .first()
                            .map(get)
                            .transpose()?
                            .unwrap_or(DmValue::Null)
                        else {
                            return Err(EcsVmError::ExpectedEntity);
                        };
                        self.load_field(entity, &self.reference_name(Some(name))?)?
                    }
                    (13, Some(name)) => {
                        let entity = source.ok_or(EcsVmError::ExpectedEntity)?;
                        self.load_field(entity, &self.reference_name(Some(name))?)?
                    }
                    other => {
                        return Err(EcsVmError::Unsupported(format!(
                            "Remove reference {other:?}"
                        )));
                    }
                };
                let rhs = inputs.last().map(get).transpose()?.unwrap_or(DmValue::Null);
                let result = match current {
                    DmValue::List(list) => {
                        list.remove(&rhs);
                        DmValue::List(list)
                    }
                    DmValue::AssociativeList(list) => {
                        list.remove(&rhs);
                        DmValue::AssociativeList(list)
                    }
                    value => binary(BinaryOperation::Subtract, value, rhs)?,
                };
                match (kind, payload) {
                    (2, _) => *return_value = result.clone(),
                    (7, _) => {
                        let collection = inputs.first().map(get).transpose()?.ok_or_else(|| {
                            EcsVmError::Unsupported("Remove list collection input".into())
                        })?;
                        let key = inputs.get(1).map(get).transpose()?.ok_or_else(|| {
                            EcsVmError::Unsupported("Remove list key input".into())
                        })?;
                        self.list_set(&collection, key, result.clone())?;
                    }
                    (8, Some(index)) => arguments[index as usize] = result.clone(),
                    (9, Some(index)) => locals[index as usize] = result.clone(),
                    (10, Some(index)) => {
                        *self
                            .world
                            .resource::<DmGlobals>()
                            .0
                            .get_mut(index as usize)
                            .ok_or(EcsVmError::InvalidGlobal(index))? = result.clone()
                    }
                    (12, Some(name)) => {
                        let DmValue::Entity(entity) = inputs
                            .first()
                            .map(get)
                            .transpose()?
                            .unwrap_or(DmValue::Null)
                        else {
                            return Err(EcsVmError::ExpectedEntity);
                        };
                        self.store_field(
                            entity,
                            &self.reference_name(Some(name))?,
                            result.clone(),
                        )?;
                    }
                    (13, Some(name)) => {
                        let entity = source.ok_or(EcsVmError::ExpectedEntity)?;
                        self.store_field(
                            entity,
                            &self.reference_name(Some(name))?,
                            result.clone(),
                        )?;
                    }
                    _ => unreachable!(),
                }
                Some(result)
            }
            0x20 => {
                match inputs
                    .first()
                    .map(get)
                    .transpose()?
                    .unwrap_or(DmValue::Null)
                {
                    DmValue::Null => {}
                    DmValue::Entity(entity) => {
                        // `del` is idempotent from DM's point of view: a stale
                        // reference has already become null and needs no work.
                        if self.world.get_entity(entity).is_ok()
                            && self.world.get::<DmDeleting>(entity).is_none()
                        {
                            let type_id = runtime::entity_type(&self.world, entity)?;
                            self.world.entity_mut(entity).insert(DmDeleting);
                            if let Some(procedure) = self.runtime.resolve_proc(type_id, "Del", 0) {
                                return Ok(OperationEffect::Call(PendingCall {
                                    procedure,
                                    arguments: Vec::new(),
                                    source: Some(entity),
                                    continuation: CallContinuation::DeleteObject {
                                        entity,
                                        output_count,
                                    },
                                }));
                            }
                            self.finalize_delete(entity)?;
                        }
                    }
                    _ => return Err(EcsVmError::ExpectedEntity),
                }
                None
            }
            0x3d => {
                let recipient = inputs
                    .first()
                    .map(get)
                    .transpose()?
                    .unwrap_or(DmValue::Null);
                let body = inputs.get(1).map(get).transpose()?.unwrap_or(DmValue::Null);
                let options = inputs
                    .get(2)
                    .map(get)
                    .transpose()?
                    .map(|value| self.stringify(&value))
                    .unwrap_or_default();
                self.record_browse_control(&recipient, &options);
                self.runtime.ui_event(
                    &mut self.world,
                    DmUiEvent::Browse {
                        recipient,
                        body,
                        options,
                    },
                )?;
                None
            }
            0x3e => {
                let recipient = inputs
                    .first()
                    .map(get)
                    .transpose()?
                    .unwrap_or(DmValue::Null);
                let resource = inputs.get(1).map(get).transpose()?.unwrap_or(DmValue::Null);
                let filename = match inputs.get(2).map(get).transpose()?.unwrap_or(DmValue::Null) {
                    DmValue::Null => None,
                    value => Some(self.stringify(&value)),
                };
                self.runtime.ui_event(
                    &mut self.world,
                    DmUiEvent::BrowseResource {
                        recipient,
                        resource,
                        filename,
                    },
                )?;
                None
            }
            0x3f => {
                let recipient = inputs
                    .first()
                    .map(get)
                    .transpose()?
                    .unwrap_or(DmValue::Null);
                let message = inputs.get(1).map(get).transpose()?.unwrap_or(DmValue::Null);
                let control = inputs
                    .get(2)
                    .map(get)
                    .transpose()?
                    .map(|value| self.stringify(&value))
                    .unwrap_or_default();
                self.runtime.ui_event(
                    &mut self.world,
                    DmUiEvent::OutputControl {
                        recipient,
                        message,
                        control,
                    },
                )?;
                None
            }
            0x09 | 0x85 => {
                let value = inputs.last().map(get).transpose()?.unwrap_or(DmValue::Null);
                let output = (opcode == 0x09).then(|| value.clone());
                let reference = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::Reference { kind, payload } => Some((*kind, *payload)),
                        _ => None,
                    })
                    .ok_or_else(|| EcsVmError::Unsupported("Assign has no reference".into()))?;
                match reference {
                    (2, _) => *return_value = value,
                    (3, _) => {
                        *usr_slot = match value {
                            DmValue::Null => None,
                            DmValue::Entity(entity) => Some(entity),
                            _ => return Err(EcsVmError::ExpectedEntity),
                        };
                    }
                    (7, _) => {
                        let collection = inputs.first().map(get).transpose()?.ok_or_else(|| {
                            EcsVmError::Unsupported("AssignNoPush list input".into())
                        })?;
                        let key = inputs.get(1).map(get).transpose()?.ok_or_else(|| {
                            EcsVmError::Unsupported("AssignNoPush list key".into())
                        })?;
                        self.list_set(&collection, key, value)?;
                    }
                    (9, Some(index)) => {
                        *locals
                            .get_mut(index as usize)
                            .ok_or(EcsVmError::InvalidLocal(index as u8))? = value
                    }
                    (8, Some(index)) => {
                        *arguments
                            .get_mut(index as usize)
                            .ok_or(EcsVmError::InvalidArgument(index as u8))? = value
                    }
                    (10, Some(index)) => self.store_global(index, value)?,
                    (12, Some(name)) => {
                        let owner = inputs
                            .first()
                            .map(get)
                            .transpose()?
                            .unwrap_or(DmValue::Null);
                        let name = self.reference_name(Some(name))?;
                        match owner {
                            DmValue::Entity(entity) => self.store_field(entity, &name, value)?,
                            DmValue::List(list) | DmValue::AssociativeList(list)
                                if name == "len" =>
                            {
                                let DmValue::Number(length) = value else {
                                    return Err(EcsVmError::ExpectedNumber);
                                };
                                if !length.is_finite() || length < 0.0 || length > 16_777_216.0 {
                                    return Err(EcsVmError::Unsupported(format!(
                                        "invalid list length {length}"
                                    )));
                                }
                                list.set_len(length as usize);
                            }
                            _ => return Err(EcsVmError::ExpectedEntity),
                        }
                    }
                    (13, Some(name)) => {
                        let entity = source.ok_or(EcsVmError::ExpectedEntity)?;
                        let name = self.reference_name(Some(name))?;
                        let trace_store = trace_procedure(procedure_id)
                            && matches!(value, DmValue::Null | DmValue::Number(0.0));
                        if trace_store {
                            eprintln!(
                                "DM_FIELD_TRACE stage=before procedure={procedure_id} entity={entity:?} name={name:?} resolution={:?} value={value:?} previous={:?}",
                                self.resolve_field_inline_cached(
                                    runtime::entity_type(&self.world, entity)?,
                                    &name
                                ),
                                self.load_field(entity, &name)
                            );
                        }
                        self.store_field(entity, &name, value)?;
                        if trace_store {
                            eprintln!(
                                "DM_FIELD_TRACE stage=after procedure={procedure_id} entity={entity:?} name={name:?} stored={:?}",
                                self.load_field(entity, &name)
                            );
                        }
                    }
                    other => {
                        return Err(EcsVmError::Unsupported(format!(
                            "AssignNoPush reference {other:?}"
                        )));
                    }
                }
                output
            }
            0x1a | 0x84 => {
                let value = inputs.last().map(get).transpose()?.unwrap_or(DmValue::Null);
                let (kind, payload) = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::Reference { kind, payload } => Some((*kind, *payload)),
                        _ => None,
                    })
                    .ok_or_else(|| {
                        EcsVmError::Unsupported("AppendNoPush has no reference".into())
                    })?;
                let list_value = match (kind, payload) {
                    (2, _) => return_value.clone(),
                    (7, _) => {
                        let collection = inputs.first().map(get).transpose()?.ok_or_else(|| {
                            EcsVmError::Unsupported("AppendNoPush list input".into())
                        })?;
                        let key = inputs.get(1).map(get).transpose()?.ok_or_else(|| {
                            EcsVmError::Unsupported("AppendNoPush list key".into())
                        })?;
                        self.list_get(&collection, &key)?
                    }
                    (8, Some(index)) => arguments
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidArgument(index as u8))?,
                    (9, Some(index)) => locals
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidLocal(index as u8))?,
                    (10, Some(index)) => self
                        .world
                        .resource::<DmGlobals>()
                        .0
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidGlobal(index))?,
                    (12, Some(name)) => {
                        let owner = inputs
                            .first()
                            .map(get)
                            .transpose()?
                            .unwrap_or(DmValue::Null);
                        let name = self.reference_name(Some(name))?;
                        match owner {
                            DmValue::Entity(entity) => self.load_field(entity, &name)?,
                            DmValue::List(list) | DmValue::AssociativeList(list)
                                if name == "len" =>
                            {
                                DmValue::Number(list.len() as f64)
                            }
                            _ => return Err(EcsVmError::ExpectedEntity),
                        }
                    }
                    (13, Some(name)) => {
                        let entity = source.ok_or(EcsVmError::ExpectedEntity)?;
                        let name =
                            self.module.strings.get(name as usize).ok_or_else(|| {
                                EcsVmError::UnknownField(format!("string {name}"))
                            })?;
                        self.load_field(entity, name)?
                    }
                    other => {
                        return Err(EcsVmError::Unsupported(format!(
                            "AppendNoPush reference {other:?}"
                        )));
                    }
                };
                if let DmValue::List(list) | DmValue::AssociativeList(list) = &list_value {
                    match &value {
                        DmValue::List(rhs) | DmValue::AssociativeList(rhs) => {
                            let associations = rhs.association_entries();
                            for item in rhs.values() {
                                if let Some((_, associated)) =
                                    associations.iter().find(|(key, _)| key == &item)
                                {
                                    list.set(item, associated.clone())?;
                                } else {
                                    list.push(item)?;
                                }
                            }
                        }
                        value => list.push(value.clone())?,
                    }
                    return finish((opcode == 0x1a).then(|| list_value.clone()));
                }
                // OpenDream AppendHelper treats null as a null object reference
                // and assigns the RHS directly, retaining object/list identity.
                let combined = if matches!(list_value, DmValue::Null) {
                    value.clone()
                } else {
                    binary(BinaryOperation::Add, list_value.clone(), value.clone()).map_err(
                        |error| EcsVmError::Unsupported(format!(
                            "AppendNoPush target=({kind}, {payload:?}) current={list_value:?} rhs={value:?}: {error}"
                        )),
                    )?
                };
                let output = (opcode == 0x1a).then(|| combined.clone());
                match (kind, payload) {
                    (2, _) => *return_value = combined,
                    (7, _) => {
                        let collection = inputs.first().map(get).transpose()?.ok_or_else(|| {
                            EcsVmError::Unsupported("AppendNoPush list input".into())
                        })?;
                        let key = inputs.get(1).map(get).transpose()?.ok_or_else(|| {
                            EcsVmError::Unsupported("AppendNoPush list key".into())
                        })?;
                        self.list_set(&collection, key, combined)?;
                    }
                    (8, Some(index)) => {
                        *arguments
                            .get_mut(index as usize)
                            .ok_or(EcsVmError::InvalidArgument(index as u8))? = combined
                    }
                    (9, Some(index)) => {
                        *locals
                            .get_mut(index as usize)
                            .ok_or(EcsVmError::InvalidLocal(index as u8))? = combined
                    }
                    (10, Some(index)) => self.store_global(index, combined)?,
                    (12, Some(name)) => {
                        let owner = inputs
                            .first()
                            .map(get)
                            .transpose()?
                            .unwrap_or(DmValue::Null);
                        let name = self.reference_name(Some(name))?;
                        match owner {
                            DmValue::Entity(entity) => self.store_field(entity, &name, combined)?,
                            DmValue::List(list) | DmValue::AssociativeList(list)
                                if name == "len" =>
                            {
                                let DmValue::Number(length) = combined else {
                                    return Err(EcsVmError::ExpectedNumber);
                                };
                                if !length.is_finite() || length < 0.0 || length > 16_777_216.0 {
                                    return Err(EcsVmError::Unsupported(format!(
                                        "invalid list length {length}"
                                    )));
                                }
                                list.set_len(length as usize);
                            }
                            _ => return Err(EcsVmError::ExpectedEntity),
                        }
                    }
                    (13, Some(name)) => {
                        let entity = source.ok_or(EcsVmError::ExpectedEntity)?;
                        let name = self.reference_name(Some(name))?;
                        self.store_field(entity, &name, combined)?;
                    }
                    _ => unreachable!("reference was validated while loading"),
                }
                output
            }
            0x86 => {
                let (kind, payload) = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::Reference { kind, payload } => Some((*kind, *payload)),
                        _ => None,
                    })
                    .ok_or_else(|| EcsVmError::Unsupported("dereference has no owner".into()))?;
                let owner = match (kind, payload) {
                    (1, _) => source.map(DmValue::Entity).unwrap_or(DmValue::Null),
                    (2, _) => return_value.clone(),
                    (3, _) => usr.map(DmValue::Entity).unwrap_or(DmValue::Null),
                    (4, _) => DmValue::List(args_list.clone()),
                    (5, _) => self.dm_world.map(DmValue::Entity).ok_or_else(|| {
                        EcsVmError::Unsupported(
                            "world reference before singleton allocation".into(),
                        )
                    })?,
                    (8, Some(index)) => arguments
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidArgument(index as u8))?,
                    (9, Some(index)) => locals
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidLocal(index as u8))?,
                    (10, Some(index)) => self
                        .world
                        .resource::<DmGlobals>()
                        .0
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidGlobal(index))?,
                    (13, Some(name)) => {
                        let entity = source.ok_or(EcsVmError::ExpectedEntity)?;
                        let name = self.reference_name(Some(name))?;
                        self.load_field(entity, &name)?
                    }
                    other => {
                        return Err(EcsVmError::Unsupported(format!(
                            "dereference owner {other:?}"
                        )));
                    }
                };
                let name = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::String(id) => self.module.strings.get(*id as usize),
                        _ => None,
                    })
                    .ok_or_else(|| EcsVmError::UnknownField("dereference string".into()))?;
                Some(match owner {
                    DmValue::Entity(entity) if name == "transform" => {
                        // Transform is the only field whose read may allocate
                        // a host-backed matrix and therefore needs `&mut self`.
                        // Keep the ordinary dereference hot path borrowed and
                        // allocation-free.
                        let name = name.clone();
                        self.dereference_expression_field(entity, &name)?
                    }
                    DmValue::Entity(entity) => self.dereference_field(entity, name)?,
                    DmValue::Type(type_id) if name == "type" => DmValue::Type(type_id),
                    DmValue::Type(type_id) if name == "parent_type" => self
                        .runtime
                        .parent_type_id(type_id)
                        .map(DmValue::Type)
                        .unwrap_or(DmValue::Null),
                    DmValue::Type(type_id) => self
                        .runtime
                        .initial_field(type_id, &name)
                        .unwrap_or(DmValue::Null),
                    DmValue::List(list) | DmValue::AssociativeList(list) if name == "len" => {
                        DmValue::Number(list.len() as f64)
                    }
                    DmValue::Procedure(procedure) => self
                        .runtime
                        .procedure_field(procedure, &name)
                        .ok_or_else(|| {
                            EcsVmError::Unsupported(format!(
                                "unknown procedure field `{name}` on procedure {procedure}"
                            ))
                        })?,
                    DmValue::Null => DmValue::Null,
                    value => {
                        return Err(EcsVmError::Unsupported(format!(
                            "dereference {name} on {value:?}"
                        )));
                    }
                })
            }
            0x9a | 0x9b => {
                let mut pending = None;
                let mut cursor = 0usize;
                for operand in operands {
                    match operand {
                        OpenDreamOperand::Float(value) => {
                            pending = Some(DmValue::Number(*value as f64))
                        }
                        OpenDreamOperand::Reference { kind, payload } => {
                            let value = pending.take().ok_or_else(|| {
                                EcsVmError::Unsupported("float assignment has no value".into())
                            })?;
                            match (*kind, *payload) {
                                (2, _) => *return_value = value,
                                (7, _) => {
                                    let collection =
                                        inputs.get(cursor).map(get).transpose()?.ok_or_else(
                                            || {
                                                EcsVmError::Unsupported(
                                                    "float assignment list input".into(),
                                                )
                                            },
                                        )?;
                                    let key =
                                        inputs.get(cursor + 1).map(get).transpose()?.ok_or_else(
                                            || {
                                                EcsVmError::Unsupported(
                                                    "float assignment list key".into(),
                                                )
                                            },
                                        )?;
                                    cursor += 2;
                                    self.list_set(&collection, key, value)?;
                                }
                                (8, Some(index)) => {
                                    *arguments
                                        .get_mut(index as usize)
                                        .ok_or(EcsVmError::InvalidArgument(index as u8))? = value
                                }
                                (9, Some(index)) => {
                                    *locals
                                        .get_mut(index as usize)
                                        .ok_or(EcsVmError::InvalidLocal(index as u8))? = value
                                }
                                (10, Some(index)) => self.store_global(index, value)?,
                                (12, Some(name)) => {
                                    let owner = inputs
                                        .get(cursor)
                                        .map(get)
                                        .transpose()?
                                        .ok_or(EcsVmError::ExpectedEntity)?;
                                    cursor += 1;
                                    let name = self.reference_name(Some(name))?;
                                    match owner {
                                        DmValue::Entity(entity) => {
                                            self.store_field(entity, &name, value)?
                                        }
                                        DmValue::List(list) | DmValue::AssociativeList(list)
                                            if name == "len" =>
                                        {
                                            let length = match value {
                                                DmValue::Number(value)
                                                    if value.is_finite() && value >= 0.0 =>
                                                {
                                                    value as usize
                                                }
                                                DmValue::Null => 0,
                                                _ => return Err(EcsVmError::ExpectedNumber),
                                            };
                                            list.set_len(length);
                                        }
                                        _ => return Err(EcsVmError::ExpectedEntity),
                                    }
                                }
                                (13, Some(name)) => {
                                    let entity = source.ok_or(EcsVmError::ExpectedEntity)?;
                                    let name = self.reference_name(Some(name))?;
                                    self.store_field(entity, &name, value)?;
                                }
                                other => {
                                    return Err(EcsVmError::Unsupported(format!(
                                        "float assignment reference {other:?}"
                                    )));
                                }
                            }
                        }
                        _ => {}
                    }
                }
                None
            }
            0x96 => {
                let reference = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::Reference { kind, payload } => Some((*kind, *payload)),
                        _ => None,
                    })
                    .ok_or_else(|| EcsVmError::Unsupported("NullRef has no reference".into()))?;
                match reference {
                    // Global initialization and server-originated calls have no usr.
                    // Clearing that already-null implicit reference is observable as
                    // a no-op; a future client call-context component will carry it.
                    (3, _) => {}
                    (2, _) => *return_value = DmValue::Null,
                    (7, _) => {
                        let collection =
                            inputs.first().map(get).transpose()?.ok_or_else(|| {
                                EcsVmError::Unsupported("NullRef list input".into())
                            })?;
                        let key =
                            inputs.get(1).map(get).transpose()?.ok_or_else(|| {
                                EcsVmError::Unsupported("NullRef list key".into())
                            })?;
                        self.list_set(&collection, key, DmValue::Null)?;
                    }
                    (8, Some(index)) => {
                        *arguments
                            .get_mut(index as usize)
                            .ok_or(EcsVmError::InvalidArgument(index as u8))? = DmValue::Null
                    }
                    (9, Some(index)) => {
                        *locals
                            .get_mut(index as usize)
                            .ok_or(EcsVmError::InvalidLocal(index as u8))? = DmValue::Null
                    }
                    (10, Some(index)) => self.store_global(index, DmValue::Null)?,
                    (12, Some(name)) => {
                        let owner = inputs
                            .first()
                            .map(get)
                            .transpose()?
                            .unwrap_or(DmValue::Null);
                        let DmValue::Entity(entity) = owner else {
                            return Err(EcsVmError::ExpectedEntity);
                        };
                        let name = self.reference_name(Some(name))?;
                        self.store_field(entity, &name, DmValue::Null)?;
                    }
                    (13, Some(name)) => {
                        let entity = source.ok_or(EcsVmError::ExpectedEntity)?;
                        let name = self.reference_name(Some(name))?;
                        self.store_field(entity, &name, DmValue::Null)?;
                    }
                    other => {
                        return Err(EcsVmError::Unsupported(format!(
                            "NullRef reference {other:?}"
                        )));
                    }
                }
                None
            }
            0x97 => {
                let (kind, payload) = operands
                    .iter()
                    .find_map(|operand| match operand {
                        OpenDreamOperand::Reference { kind, payload } => Some((*kind, *payload)),
                        _ => None,
                    })
                    .ok_or_else(|| {
                        EcsVmError::Unsupported("ReturnReferenceValue has no reference".into())
                    })?;
                Some(match (kind, payload) {
                    (0, _) => DmValue::Null,
                    (1, _) => source.map(DmValue::Entity).unwrap_or(DmValue::Null),
                    (2, _) => return_value.clone(),
                    (4, _) => DmValue::List(args_list.clone()),
                    (8, Some(index)) => arguments
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidArgument(index as u8))?,
                    (9, Some(index)) => locals
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidLocal(index as u8))?,
                    (10, Some(index)) => self
                        .world
                        .resource::<DmGlobals>()
                        .0
                        .get(index as usize)
                        .cloned()
                        .ok_or(EcsVmError::InvalidGlobal(index))?,
                    (12, Some(name)) => {
                        let DmValue::Entity(entity) = inputs
                            .first()
                            .map(get)
                            .transpose()?
                            .unwrap_or(DmValue::Null)
                        else {
                            return Err(EcsVmError::ExpectedEntity);
                        };
                        let name = self.reference_name(Some(name))?;
                        self.load_field(entity, &name)?
                    }
                    (13, Some(name)) => {
                        let entity = source.ok_or(EcsVmError::ExpectedEntity)?;
                        let name = self.reference_name(Some(name))?;
                        self.load_field(entity, &name)?
                    }
                    other => {
                        return Err(EcsVmError::Unsupported(format!(
                            "ReturnReferenceValue reference {other:?}"
                        )));
                    }
                })
            }
            other => {
                let input_values = inputs.iter().map(get).collect::<Result<Vec<_>, _>>()?;
                let input_summary: Vec<_> = input_values
                    .iter()
                    .take(8)
                    .map(|value| {
                        let rendered = format!("{value:?}");
                        let mut abbreviated: String = rendered.chars().take(256).collect();
                        if rendered.chars().count() > 256 {
                            abbreviated.push_str("…");
                        }
                        abbreviated
                    })
                    .collect();
                return Err(EcsVmError::Unsupported(format!(
                    "OpenDream opcode 0x{other:02x} operands={operands:?} inputs={input_summary:?}{}",
                    if input_values.len() > input_summary.len() {
                        format!(" (+{} more)", input_values.len() - input_summary.len())
                    } else {
                        String::new()
                    }
                )));
            }
        };
        finish(result)
    }
}

fn savefile_sidecar_path(source: &Path) -> PathBuf {
    let mut value = source.as_os_str().to_owned();
    value.push(".rustydream.json");
    PathBuf::from(value)
}

fn construction_entity(continuation: &CallContinuation) -> Option<Entity> {
    match continuation {
        CallContinuation::ConstructorInitializer { entity, .. }
        | CallContinuation::ConstructorNew { entity, .. } => Some(*entity),
        CallContinuation::Value { .. } | CallContinuation::DeleteObject { .. } => None,
    }
}

fn normalize_opendream_result(
    result: Option<DmValue>,
    output_count: u16,
) -> Result<Option<DmValue>, EcsVmError> {
    match (result, output_count) {
        (None, 0) => Ok(None),
        (Some(DmValue::Tuple(items)), count) if items.len() == count as usize => {
            Ok(Some(DmValue::Tuple(items)))
        }
        (Some(value), 1) => Ok(Some(DmValue::Tuple(vec![value]))),
        (result, count) => Err(EcsVmError::Unsupported(format!(
            "OpenDream operation returned {result:?} for {count} outputs"
        ))),
    }
}

fn list_reference(value: &DmValue) -> Result<&DmList, EcsVmError> {
    match value {
        DmValue::List(list) | DmValue::AssociativeList(list) => Ok(list),
        _ => Err(EcsVmError::ExpectedList),
    }
}

/// Materialize positional `arglist()` values. OpenDream treats null as an
/// empty argument list; native call fast paths must preserve the same rule as
/// the canonical MIR call materializer.
fn arg_list_values(value: &DmValue) -> Result<Vec<DmValue>, EcsVmError> {
    match value {
        DmValue::Null => Ok(Vec::new()),
        DmValue::List(list) | DmValue::AssociativeList(list) => Ok(list.values()),
        _ => Err(EcsVmError::ExpectedList),
    }
}

fn multidimensional_list(dimensions: &[usize], depth: usize) -> Result<DmValue, EcsVmError> {
    if dimensions
        .iter()
        .try_fold(1usize, |total, dimension| total.checked_mul(*dimension))
        .is_none_or(|total| total > 16_777_216)
    {
        return Err(EcsVmError::Unsupported(
            "multidimensional list exceeds allocation limit".into(),
        ));
    }
    let Some(&length) = dimensions.get(depth) else {
        return Ok(DmValue::list(Vec::new()));
    };
    let mut values = Vec::with_capacity(length);
    if depth + 1 == dimensions.len() {
        values.resize(length, DmValue::Null);
    } else {
        for _ in 0..length {
            values.push(multidimensional_list(dimensions, depth + 1)?);
        }
    }
    Ok(DmValue::list(values))
}

fn format_dm_string(
    template: &str,
    values: &[DmValue],
    stringify: impl Fn(&DmValue) -> String,
    reference_string: impl Fn(&DmValue) -> String,
) -> Result<String, EcsVmError> {
    let mut output = String::with_capacity(template.len());
    let mut next = 0usize;
    for character in template.chars() {
        let code = character as u32;
        if code & 0xff00 != 0xff00 {
            output.push(character);
            continue;
        }
        if code <= 0xff03 {
            let value = values.get(next).ok_or_else(|| {
                EcsVmError::Unsupported("format string consumed too many values".into())
            })?;
            next += 1;
            match code & 0xff {
                0 | 1 => output.push_str(&stringify(value)),
                2 => {}
                3 => output.push_str(&reference_string(value)),
                _ => unreachable!(),
            }
        }
        // Article, pronoun, style and icon macros need richer datum and client
        // context. They intentionally emit no bytes until that context exists.
    }
    if next != values.len() {
        return Err(EcsVmError::Unsupported(format!(
            "format string consumed {next} of {} values",
            values.len()
        )));
    }
    Ok(output)
}

pub(crate) fn dm_string(value: &DmValue) -> String {
    match value {
        DmValue::Null => String::new(),
        DmValue::Number(value) if value.fract() == 0.0 => format!("{value:.0}"),
        DmValue::Number(value) => value.to_string(),
        DmValue::String(value) | DmValue::TypePath(value) | DmValue::ResourcePath(value) => {
            value.clone()
        }
        DmValue::Type(id) => format!("type#{id}"),
        DmValue::Procedure(id) => format!("proc#{id}"),
        DmValue::Resource(id) => format!("resource#{id}"),
        DmValue::Entity(entity) => format!("[0x{:x}]", entity.to_bits()),
        DmValue::List(list) | DmValue::AssociativeList(list) => list
            .values()
            .iter()
            .map(dm_string)
            .collect::<Vec<_>>()
            .join(","),
        DmValue::Tuple(values) => values.iter().map(dm_string).collect::<Vec<_>>().join(","),
        DmValue::OutputTarget(DmOutputTarget::WorldLog) => "world.log".into(),
        DmValue::OutputTarget(DmOutputTarget::Entity(entity)) => {
            format!("0x{:x}", entity.to_bits())
        }
        DmValue::Raw(value) => value.clone(),
    }
}

fn operation_may_mutate_arguments(operation: &Operation) -> bool {
    match operation {
        Operation::Store {
            place: Place::Argument(_),
            ..
        } => true,
        Operation::OpenDream { operands, .. } => operands
            .iter()
            .any(|operand| matches!(operand, OpenDreamOperand::Reference { kind: 8, .. })),
        _ => false,
    }
}

fn operation_may_mutate_locals(operation: &Operation) -> bool {
    match operation {
        Operation::Store {
            place: Place::Local(_),
            ..
        } => true,
        Operation::OpenDream { operands, .. } => operands
            .iter()
            .any(|operand| matches!(operand, OpenDreamOperand::Reference { kind: 9, .. })),
        _ => false,
    }
}

fn operation_may_read_arguments(operation: &Operation) -> bool {
    match operation {
        Operation::Load {
            place: Place::Argument(_),
        } => true,
        Operation::Call {
            arguments: CallArguments::ForwardCurrent,
            ..
        } => true,
        Operation::PeekReference { reference, .. } => {
            matches!(reference, OpenDreamOperand::Reference { kind: 4 | 8, .. })
        }
        Operation::OpenDream { operands, .. } => operands
            .iter()
            .any(|operand| matches!(operand, OpenDreamOperand::Reference { kind: 4 | 8, .. })),
        _ => false,
    }
}

fn procedure_needs_live_args(procedure: &mir::Procedure) -> bool {
    procedure.blocks.iter().any(|block| {
        block
            .instructions
            .iter()
            .any(|instruction| match &instruction.operation {
                Operation::Call {
                    arguments: CallArguments::ForwardCurrent,
                    ..
                } => true,
                Operation::PeekReference { reference, .. } => {
                    matches!(reference, OpenDreamOperand::Reference { kind: 4, .. })
                }
                Operation::OpenDream { operands, .. } => operands
                    .iter()
                    .any(|operand| matches!(operand, OpenDreamOperand::Reference { kind: 4, .. })),
                _ => false,
            })
    })
}

fn slow_operation_threshold() -> Option<Duration> {
    static THRESHOLD: OnceLock<Option<Duration>> = OnceLock::new();
    *THRESHOLD.get_or_init(|| {
        std::env::var("RUSTYDREAM_SLOW_OPERATION_MS")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|milliseconds| *milliseconds > 0)
            .map(Duration::from_millis)
    })
}

fn binary(operation: BinaryOperation, lhs: DmValue, rhs: DmValue) -> Result<DmValue, EcsVmError> {
    let comparison = |value| Ok(DmValue::Number(if value { 1.0 } else { 0.0 }));
    match operation {
        BinaryOperation::Equal => comparison(lhs == rhs),
        BinaryOperation::NotEqual => comparison(lhs != rhs),
        BinaryOperation::Subtract
            if matches!(lhs, DmValue::List(_) | DmValue::AssociativeList(_)) =>
        {
            let lhs = list_reference(&lhs)?.values();
            let removals = match &rhs {
                DmValue::List(list) | DmValue::AssociativeList(list) => list.values(),
                value => vec![value.clone()],
            };
            Ok(DmValue::list(
                lhs.into_iter()
                    .filter(|value| !removals.contains(value))
                    .collect(),
            ))
        }
        BinaryOperation::Add if matches!(lhs, DmValue::List(_) | DmValue::AssociativeList(_)) => {
            let mut result = list_reference(&lhs)?.values();
            match &rhs {
                DmValue::List(list) | DmValue::AssociativeList(list) => {
                    result.extend(list.values())
                }
                value => result.push(value.clone()),
            }
            Ok(DmValue::list(result))
        }
        BinaryOperation::Add
            if matches!(lhs, DmValue::String(_)) || matches!(rhs, DmValue::String(_)) =>
        {
            Ok(DmValue::String(format!(
                "{}{}",
                dm_string(&lhs),
                dm_string(&rhs)
            )))
        }
        BinaryOperation::Less
        | BinaryOperation::LessEqual
        | BinaryOperation::Greater
        | BinaryOperation::GreaterEqual
            if matches!((&lhs, &rhs), (DmValue::String(_), DmValue::String(_))) =>
        {
            let (DmValue::String(lhs), DmValue::String(rhs)) = (&lhs, &rhs) else {
                unreachable!()
            };
            comparison(match operation {
                BinaryOperation::Less => lhs < rhs,
                BinaryOperation::LessEqual => lhs <= rhs,
                BinaryOperation::Greater => lhs > rhs,
                BinaryOperation::GreaterEqual => lhs >= rhs,
                _ => unreachable!(),
            })
        }
        operation => {
            let numeric = |value| match value {
                DmValue::Number(value) => Ok(value),
                DmValue::Null => Ok(0.0),
                _ => Err(EcsVmError::ExpectedNumber),
            };
            let lhs = numeric(lhs)?;
            let rhs = numeric(rhs)?;
            Ok(match operation {
                BinaryOperation::Add => DmValue::Number(lhs + rhs),
                BinaryOperation::Subtract => DmValue::Number(lhs - rhs),
                BinaryOperation::Multiply => DmValue::Number(lhs * rhs),
                BinaryOperation::Divide if rhs == 0.0 => return Err(EcsVmError::DivisionByZero),
                BinaryOperation::Divide => DmValue::Number(lhs / rhs),
                BinaryOperation::Modulus if rhs == 0.0 => return Err(EcsVmError::DivisionByZero),
                BinaryOperation::Modulus => DmValue::Number(lhs % rhs),
                BinaryOperation::Less => DmValue::Number((lhs < rhs) as u8 as f64),
                BinaryOperation::LessEqual => DmValue::Number((lhs <= rhs) as u8 as f64),
                BinaryOperation::Greater => DmValue::Number((lhs > rhs) as u8 as f64),
                BinaryOperation::GreaterEqual => DmValue::Number((lhs >= rhs) as u8 as f64),
                _ => unreachable!(),
            })
        }
    }
}

fn unary(
    runtime: &dyn GeneratedRuntime,
    operation: UnaryOperation,
    value: DmValue,
) -> Result<DmValue, EcsVmError> {
    match operation {
        UnaryOperation::BooleanNot => {
            return Ok(DmValue::Number((!value.truthy()) as u8 as f64));
        }
        UnaryOperation::IsNull => {
            return Ok(DmValue::Number(matches!(value, DmValue::Null) as u8 as f64));
        }
        UnaryOperation::Length => {
            return Ok(DmValue::Number(match value {
                DmValue::Null => 0.0,
                DmValue::String(value) => value.chars().count() as f64,
                DmValue::List(list) | DmValue::AssociativeList(list) => list.len() as f64,
                DmValue::Resource(id) => runtime
                    .resource_path(id)
                    .and_then(|path| bounded_runtime_file_len(runtime, &path))
                    .unwrap_or(0) as f64,
                DmValue::ResourcePath(path) => {
                    bounded_runtime_file_len(runtime, &path).unwrap_or(0) as f64
                }
                // BYOND's length() is a permissive query. Values without a
                // length (including ordinary datums) report zero; signal code
                // relies on this to distinguish one listener from a list.
                _ => 0.0,
            }));
        }
        _ => {}
    }
    let number = match value {
        DmValue::Number(value) => value as f32,
        // BYOND's unary numeric opcodes read the float payload without a
        // runtime type check. Null and every other non-number therefore
        // coerce to zero (OpenDream's UnsafeGetValueAsFloat behavior).
        _ => 0.0,
    };
    let result = match operation {
        UnaryOperation::Negate => -number,
        // BYOND numeric bitwise operators have an effective unsigned width
        // of 24 bits. Preserve that language rule instead of leaking Rust's
        // signed 32-bit complement into DM values.
        UnaryOperation::BitNot => ((!(number as i32)) & 0x00ff_ffff) as f32,
        UnaryOperation::Abs => number.abs(),
        UnaryOperation::Sqrt => number.sqrt(),
        UnaryOperation::Sin => number.to_radians().sin(),
        UnaryOperation::Cos => number.to_radians().cos(),
        UnaryOperation::Tan => number.to_radians().tan(),
        UnaryOperation::ArcSin => number.asin().to_degrees(),
        UnaryOperation::ArcCos => number.acos().to_degrees(),
        UnaryOperation::ArcTan => number.atan().to_degrees(),
        UnaryOperation::NaturalLog => number.ln(),
        UnaryOperation::BooleanNot | UnaryOperation::IsNull | UnaryOperation::Length => {
            unreachable!()
        }
    };
    Ok(DmValue::Number(result as f64))
}

fn bounded_runtime_file_len(runtime: &dyn GeneratedRuntime, path: &str) -> Option<u64> {
    let relative = std::path::Path::new(path);
    if relative.is_absolute()
        || relative.components().any(|component| {
            matches!(
                component,
                std::path::Component::ParentDir
                    | std::path::Component::RootDir
                    | std::path::Component::Prefix(_)
            )
        })
    {
        return None;
    }
    let metadata = std::fs::metadata(runtime.sandbox_root()?.join(relative)).ok()?;
    (metadata.is_file() && metadata.len() <= 64 * 1024 * 1024).then_some(metadata.len())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeneratedEcs {
    pub source: String,
    pub layer_count: usize,
    pub field_count: usize,
}

/// Generate project-specific Bevy component layers. Each DM type owns one
/// component containing the variables declared in that layer; concrete spawn
/// functions install the complete ancestor chain without tuple-size limits.
pub fn generate_type_layers(program: &Program) -> GeneratedEcs {
    let by_id: BTreeMap<_, _> = program
        .types
        .iter()
        .filter_map(|ty| ty.id.map(|id| (id, ty)))
        .collect();
    let mut source = String::from(
        "// @generated by rustydream-ecs\nuse bevy_ecs::prelude::*;\nuse rustydream_ecs::{DmIdentity, DmValue};\n\n",
    );
    let mut field_count = 0;
    for ty in &program.types {
        let Some(id) = ty.id else { continue };
        let name = rust_ident(&format!("DmLayer_{}_{}", id, ty.path));
        let fields = layer_fields(&by_id, ty);
        source.push_str("#[derive(Component, Debug)]\n");
        source.push_str(&format!("pub struct {name} {{\n"));
        for (index, field) in fields.iter().enumerate() {
            source.push_str(&format!(
                "    /// DM field `{}`\n    pub field_{index}: DmValue,\n",
                escape_doc(field)
            ));
            field_count += 1;
        }
        source.push_str("}\n\n");
    }
    for ty in &program.types {
        let Some(id) = ty.id else { continue };
        let function = rust_ident(&format!("spawn_type_{}_{}", id, ty.path)).to_lowercase();
        let insert = format!("insert_type_{id}");
        let name = rust_ident(&format!("DmLayer_{}_{}", id, ty.path));
        let fields = layer_fields(&by_id, ty);
        source.push_str(&format!(
            "fn {insert}(world: &mut World, entity: Entity) {{\n"
        ));
        if let Some(parent) = ty.parent_id {
            source.push_str(&format!("    insert_type_{parent}(world, entity);\n"));
        }
        source.push_str(&format!("    world.entity_mut(entity).insert({name} {{\n"));
        for index in 0..fields.len() {
            source.push_str(&format!("        field_{index}: DmValue::Null,\n"));
        }
        source.push_str("    });\n}\n\n");
        source.push_str(&format!("pub fn {function}(world: &mut World) -> Entity {{\n    let entity = world.spawn(DmIdentity {{ type_id: {id} }}).id();\n    {insert}(world, entity);\n    entity\n}}\n\n"));
    }
    GeneratedEcs {
        source,
        layer_count: program.types.iter().filter(|ty| ty.id.is_some()).count(),
        field_count,
    }
}

fn layer_fields<'a>(
    by_id: &BTreeMap<u32, &'a TypeDefinition>,
    ty: &'a TypeDefinition,
) -> Vec<&'a String> {
    let parent = ty.parent_id.and_then(|id| by_id.get(&id).copied());
    ty.variables
        .keys()
        .filter(|field| parent.is_none_or(|parent| !parent.variables.contains_key(*field)))
        .collect()
}

fn rust_ident(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for character in value.chars() {
        output.push(if character.is_ascii_alphanumeric() {
            character
        } else {
            '_'
        });
    }
    if output.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        output.insert(0, '_');
    }
    output
}

fn escape_doc(value: &str) -> String {
    value.replace('`', "\\`").replace('\n', " ")
}

pub fn constant_value(value: &Constant) -> DmValue {
    match value {
        Constant::Null => DmValue::Null,
        Constant::Number(value) => DmValue::Number(*value),
        Constant::String(value) => DmValue::String(value.clone()),
        Constant::TypeId(id) => DmValue::Type(*id),
        Constant::ProcedureId(id) => DmValue::Procedure(*id),
        Constant::PositiveInfinity => DmValue::Number(f64::INFINITY),
        Constant::NegativeInfinity => DmValue::Number(f64::NEG_INFINITY),
        Constant::List(values) => DmValue::list(values.iter().map(constant_value).collect()),
        Constant::AssociativeList(values) => DmValue::associative_list(
            values
                .iter()
                .map(|(key, value)| (constant_value(key), constant_value(value)))
                .collect(),
        ),
        Constant::Raw(value) => DmValue::Raw(value.to_string()),
        Constant::TypePath(path) => DmValue::TypePath(path.clone()),
        Constant::Resource(path) => DmValue::ResourcePath(path.clone()),
    }
}
