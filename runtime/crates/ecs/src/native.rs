use crate::{DmIdentity, DmList, DmValue, EcsVm, EcsVmError, GeneratedRuntime, dm_string};
use bevy_ecs::prelude::*;
use rustydream_ir::mir::{ConstantValue, Operation, Terminator};
use rustydream_native_core::{
    self as core, NativeHost, NativeObjectHost, NativeValue, RegexLimits, RegexObject,
    ResolvedTypeQuery, StartupObject, TypeQuery,
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

static NATIVE_TRACE_CALLS: AtomicU64 = AtomicU64::new(0);
static INITATOM_NATIVE_ATTEMPTS: AtomicU64 = AtomicU64::new(0);
static INITATOM_NATIVE_HITS: AtomicU64 = AtomicU64::new(0);
static INITATOM_NATIVE_NANOS: AtomicU64 = AtomicU64::new(0);
static INITATOM_GUARD_NANOS: AtomicU64 = AtomicU64::new(0);
static INITATOM_INITIALIZE_NANOS: AtomicU64 = AtomicU64::new(0);
static SPACE_NATIVE_HITS: AtomicU64 = AtomicU64::new(0);
static SPACE_GUARD_NANOS: AtomicU64 = AtomicU64::new(0);
static SPACE_BODY_NANOS: AtomicU64 = AtomicU64::new(0);
static SPACE_PARENT_NANOS: AtomicU64 = AtomicU64::new(0);
static OPEN_NATIVE_HITS: AtomicU64 = AtomicU64::new(0);
static OPEN_GUARD_NANOS: AtomicU64 = AtomicU64::new(0);
static OPEN_GAS_NANOS: AtomicU64 = AtomicU64::new(0);
static OPEN_AIR_STORE_NANOS: AtomicU64 = AtomicU64::new(0);
static OPEN_TURF_PARENT_NANOS: AtomicU64 = AtomicU64::new(0);
static MULTIZ_NOOP_CALLS: AtomicU64 = AtomicU64::new(0);
static MULTIZ_NOOP_NANOS: AtomicU64 = AtomicU64::new(0);
static NATIVE_TRACE_ENABLED: OnceLock<bool> = OnceLock::new();

#[derive(Default)]
pub struct NativeConversion {
    lists: BTreeMap<u64, DmList>,
}

#[derive(Component, Clone, Debug, PartialEq)]
pub struct NativeStartupObject(pub StartupObject);

#[derive(Component, Clone, Debug)]
pub(crate) struct NativeRegex(pub RegexObject);

#[derive(Component, Clone, Debug, PartialEq)]
pub struct NativeMatrix {
    /// BYOND matrix values in `(a, b, c, d, e, f)` order.
    pub values: [f64; 6],
}

impl Default for NativeMatrix {
    fn default() -> Self {
        Self {
            values: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        }
    }
}
impl NativeMatrix {
    pub fn scale(&mut self, x: f64, y: f64) {
        for index in 0..3 {
            self.values[index] *= x;
        }
        for index in 3..6 {
            self.values[index] *= y;
        }
    }
    pub fn translate(&mut self, x: f64, y: f64) {
        self.values[2] += x;
        self.values[5] += y;
    }
    pub fn multiply(&mut self, rhs: &Self) {
        let [a, b, c, d, e, f] = self.values;
        let [ra, rb, rc, rd, re, rf] = rhs.values;
        self.values = [
            a * ra + d * rb,
            b * ra + e * rb,
            c * ra + f * rb + rc,
            a * rd + d * re,
            b * rd + e * re,
            c * rd + f * re + rf,
        ];
    }
    pub fn turn(&mut self, degrees: f64) {
        let radians = degrees.to_radians();
        let rotation = Self {
            values: [
                radians.cos(),
                radians.sin(),
                0.0,
                -radians.sin(),
                radians.cos(),
                0.0,
            ],
        };
        self.multiply(&rotation);
    }
}

pub fn dm_to_native(
    world: &World,
    value: &DmValue,
    conversion: &mut NativeConversion,
) -> Result<NativeValue, EcsVmError> {
    Ok(match value {
        DmValue::Null => NativeValue::Null,
        DmValue::Number(value) => NativeValue::Number(*value),
        DmValue::String(value) => NativeValue::Text(value.clone()),
        DmValue::Type(id) => NativeValue::Type(*id),
        DmValue::Procedure(id) => NativeValue::Proc(*id),
        DmValue::Resource(id) => NativeValue::Resource(*id),
        DmValue::Entity(entity) => NativeValue::Object {
            id: entity.to_bits(),
            type_id: world
                .get::<DmIdentity>(*entity)
                .ok_or(EcsVmError::InvalidEntity(*entity))?
                .type_id,
        },
        DmValue::List(list) | DmValue::AssociativeList(list) => {
            let id = list.identity();
            conversion.lists.insert(id, list.clone());
            NativeValue::HostList {
                id,
                values: list
                    .values()
                    .iter()
                    .map(|value| dm_to_native(world, value, conversion))
                    .collect::<Result<_, _>>()?,
            }
        }
        DmValue::TypePath(path) => NativeValue::Path(path.clone()),
        DmValue::ResourcePath(path) => NativeValue::ResourcePath(path.clone()),
        DmValue::Tuple(values) => NativeValue::List(
            values
                .iter()
                .map(|value| dm_to_native(world, value, conversion))
                .collect::<Result<_, _>>()?,
        ),
        DmValue::Raw(_) | DmValue::OutputTarget(_) => {
            return Err(EcsVmError::Unsupported(format!(
                "value {value:?} cannot cross the native boundary"
            )));
        }
    })
}

pub fn native_to_dm(
    world: &World,
    value: NativeValue,
    conversion: &NativeConversion,
) -> Result<DmValue, EcsVmError> {
    Ok(match value {
        NativeValue::Null => DmValue::Null,
        NativeValue::Number(value) => DmValue::Number(value),
        NativeValue::Text(value) => DmValue::String(value),
        NativeValue::Path(value) => DmValue::TypePath(value),
        NativeValue::Type(id) => DmValue::Type(id),
        NativeValue::Proc(id) => DmValue::Procedure(id),
        NativeValue::Resource(id) => DmValue::Resource(id),
        NativeValue::ResourcePath(value) => DmValue::ResourcePath(value),
        NativeValue::Object { id, type_id } => {
            let entity = Entity::from_bits(id);
            let actual = world
                .get::<DmIdentity>(entity)
                .ok_or(EcsVmError::InvalidEntity(entity))?
                .type_id;
            if actual != type_id {
                return Err(EcsVmError::InvalidEntity(entity));
            }
            DmValue::Entity(entity)
        }
        NativeValue::HostList { id, values } => {
            if let Some(list) = conversion.lists.get(&id) {
                DmValue::List(list.clone())
            } else {
                DmValue::list(
                    values
                        .into_iter()
                        .map(|value| native_to_dm(world, value, conversion))
                        .collect::<Result<_, _>>()?,
                )
            }
        }
        NativeValue::List(values) => DmValue::list(
            values
                .into_iter()
                .map(|value| native_to_dm(world, value, conversion))
                .collect::<Result<_, _>>()?,
        ),
    })
}

struct EcsNativeHost<'a> {
    runtime: &'a dyn GeneratedRuntime,
    random_state: &'a mut u64,
    world: &'a mut World,
    object_error: Option<EcsVmError>,
}

impl NativeObjectHost for EcsNativeHost<'_> {
    fn create_startup_object(&mut self, object: StartupObject) -> NativeValue {
        let path = match &object {
            StartupObject::Image(_) => "/image",
            StartupObject::Icon(_) => "/icon",
            StartupObject::Regex(_) => "/regex",
        };
        let ResolvedTypeQuery::Type(type_id) = self
            .runtime
            .resolve_type_query(&TypeQuery::Path(path.into()))
        else {
            self.object_error = Some(EcsVmError::UnknownType(u32::MAX));
            return NativeValue::Null;
        };
        let entity = self.world.spawn(DmIdentity { type_id }).id();
        if let Err(error) = self.runtime.initialize_entity(self.world, entity, type_id) {
            self.world.despawn(entity);
            self.object_error = Some(error);
            return NativeValue::Null;
        }
        let dirty_any = self.world.resource::<crate::AppearanceDirtyAny>().0.clone();
        let dirty_queue = self
            .world
            .resource::<crate::AppearanceDirtyQueue>()
            .0
            .clone();
        if let Some(appearance) =
            crate::appearance_lists(self.runtime, type_id, entity, dirty_any, dirty_queue)
        {
            self.world.entity_mut(entity).insert(appearance);
        }
        self.world
            .entity_mut(entity)
            .insert(NativeStartupObject(object));
        NativeValue::Object {
            id: entity.to_bits(),
            type_id,
        }
    }
}

impl NativeHost for EcsNativeHost<'_> {
    fn next_random_u64(&mut self) -> u64 {
        *self.random_state = self.random_state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = *self.random_state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn resolve_type_query(&self, query: &TypeQuery) -> ResolvedTypeQuery {
        self.runtime.resolve_type_query(query)
    }

    fn descendants_inclusive(&self, type_id: u32) -> Vec<u32> {
        self.runtime.descendants_inclusive(type_id)
    }
}

fn query(value: &NativeValue) -> Option<TypeQuery> {
    match value {
        NativeValue::Type(id) => Some(TypeQuery::Type(*id)),
        NativeValue::Object { type_id, .. } => Some(TypeQuery::Object(*type_id)),
        NativeValue::Path(path) | NativeValue::Text(path) => Some(TypeQuery::Path(path.clone())),
        _ => None,
    }
}

fn native_name(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

fn text_argument(value: Option<&DmValue>) -> Option<&str> {
    match value {
        Some(DmValue::String(value)) | Some(DmValue::TypePath(value)) => Some(value),
        _ => None,
    }
}

fn integer_argument(value: Option<&DmValue>, default: isize) -> isize {
    match value {
        Some(DmValue::Number(value)) => *value as isize,
        _ => default,
    }
}

fn parse_dm_hex_color(value: &str) -> Option<([u8; 4], bool)> {
    let digits = value.strip_prefix('#')?;
    let nibble = |byte: u8| match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    };
    let pair = |bytes: &[u8], index: usize| {
        Some(nibble(*bytes.get(index)?)? * 16 + nibble(*bytes.get(index + 1)?)?)
    };
    let bytes = digits.as_bytes();
    match bytes.len() {
        3 | 4 => {
            let mut channels = [255; 4];
            for (index, byte) in bytes.iter().enumerate() {
                channels[index] = nibble(*byte)? * 17;
            }
            Some((channels, bytes.len() == 4))
        }
        6 | 8 => Some((
            [
                pair(bytes, 0)?,
                pair(bytes, 2)?,
                pair(bytes, 4)?,
                if bytes.len() == 8 {
                    pair(bytes, 6)?
                } else {
                    255
                },
            ],
            bytes.len() == 8,
        )),
        _ => None,
    }
}

fn rgb_colorspace(channels: [u8; 4], space: isize) -> Option<Vec<f64>> {
    let red = f64::from(channels[0]) / 255.0;
    let green = f64::from(channels[1]) / 255.0;
    let blue = f64::from(channels[2]) / 255.0;
    if space == 0 {
        return Some(vec![
            f64::from(channels[0]),
            f64::from(channels[1]),
            f64::from(channels[2]),
        ]);
    }
    let maximum = red.max(green).max(blue);
    let minimum = red.min(green).min(blue);
    let delta = maximum - minimum;
    let hue = if delta == 0.0 {
        0.0
    } else if maximum == red {
        60.0 * ((green - blue) / delta).rem_euclid(6.0)
    } else if maximum == green {
        60.0 * ((blue - red) / delta + 2.0)
    } else {
        60.0 * ((red - green) / delta + 4.0)
    };
    match space {
        1 => Some(vec![
            hue,
            if maximum == 0.0 {
                0.0
            } else {
                delta / maximum * 100.0
            },
            maximum * 100.0,
        ]),
        2 => {
            let lightness = (maximum + minimum) / 2.0;
            Some(vec![
                hue,
                if delta == 0.0 {
                    0.0
                } else {
                    delta / (1.0 - (2.0 * lightness - 1.0).abs()) * 100.0
                },
                lightness * 100.0,
            ])
        }
        _ => None,
    }
}

fn find_text(arguments: &[DmValue], reverse: bool, case_sensitive: bool) -> DmValue {
    let (Some(haystack), Some(needle)) = (
        text_argument(arguments.first()),
        text_argument(arguments.get(1)),
    ) else {
        return DmValue::Number(0.0);
    };
    if haystack.is_empty() || needle.is_empty() {
        return DmValue::Number(0.0);
    }
    let folded_haystack;
    let folded_needle;
    let (haystack_search, needle_search) = if case_sensitive {
        (haystack, needle)
    } else {
        folded_haystack = haystack.to_lowercase();
        folded_needle = needle.to_lowercase();
        (folded_haystack.as_str(), folded_needle.as_str())
    };
    // OpenDream's current runtime indexes UTF-16 code units. DM paths and the
    // startup/configuration strings using this fast path are ASCII, for which
    // byte and character positions are identical.
    let position = if reverse {
        let start = integer_argument(arguments.get(2), 0);
        let end = integer_argument(arguments.get(3), 1).max(1) as usize - 1;
        let upper = if start <= 0 {
            haystack_search.len().saturating_add_signed(start)
        } else {
            start as usize
        }
        .min(haystack_search.len());
        (end <= upper)
            .then(|| haystack_search.get(end..upper))
            .flatten()
            .and_then(|slice| slice.rfind(needle_search).map(|index| end + index))
    } else {
        let start = integer_argument(arguments.get(2), 1);
        let start = if start < 0 {
            haystack_search.len().saturating_add_signed(start - 1)
        } else {
            start.saturating_sub(1) as usize
        };
        let end = integer_argument(arguments.get(3), 0);
        let end = if end <= 0 {
            haystack_search.len().saturating_add_signed(end)
        } else {
            (end as usize).saturating_sub(1)
        }
        .min(haystack_search.len());
        (start <= end)
            .then(|| haystack_search.get(start..end))
            .flatten()
            .and_then(|slice| slice.find(needle_search).map(|index| start + index))
    };
    DmValue::Number(position.map_or(0.0, |position| (position + 1) as f64))
}

fn replace_text(arguments: &[DmValue], case_sensitive: bool) -> DmValue {
    let Some(haystack) = text_argument(arguments.first()) else {
        return DmValue::Null;
    };
    let Some(needle) = text_argument(arguments.get(1)) else {
        return DmValue::String(haystack.to_owned());
    };
    // BYOND coerces the replacement operand to text. In particular, numeric
    // zero is "0", not null/empty. TGUI relies on this when replacing its
    // `[tgui:strictMode]` template marker with a false boolean.
    let replacement = arguments.get(2).map(dm_string).unwrap_or_default();
    if needle.is_empty() {
        return DmValue::String(haystack.to_owned());
    }
    if case_sensitive {
        return DmValue::String(haystack.replace(needle, &replacement));
    }
    let mut result = String::new();
    let mut remaining = haystack;
    let folded_needle = needle.to_lowercase();
    loop {
        let folded = remaining.to_lowercase();
        let Some(index) = folded.find(&folded_needle) else {
            result.push_str(remaining);
            break;
        };
        result.push_str(&remaining[..index]);
        result.push_str(&replacement);
        remaining = &remaining[index + needle.len()..];
    }
    DmValue::String(result)
}

pub(crate) fn is_native_stub(procedure: &rustydream_ir::mir::Procedure) -> bool {
    if procedure
        .blocks
        .iter()
        .all(|block| block.instructions.is_empty())
    {
        return true;
    }
    let [block] = procedure.blocks.as_slice() else {
        return false;
    };
    let [instruction] = block.instructions.as_slice() else {
        return false;
    };
    matches!(
        (&instruction.operation, &block.terminator),
        (
            Operation::Constant { value: ConstantValue::Null },
            Terminator::Return { value }
        ) if instruction.result == Some(*value)
            && instruction.span.start == 0
            && instruction.span.end == 0
    )
}

pub(crate) fn accepts_unknown_named_arguments(procedure: &rustydream_ir::mir::Procedure) -> bool {
    is_native_stub(procedure) && matches!(native_name(&procedure.name), "filter")
}

impl EcsVm {
    fn native_type(&mut self, path: &'static str) -> ResolvedTypeQuery {
        if let Some(resolved) = self.native_type_cache.get(path) {
            return resolved.clone();
        }
        let resolved = self
            .runtime
            .resolve_type_query(&TypeQuery::Path(path.into()));
        self.native_type_cache.insert(path, resolved.clone());
        resolved
    }

    fn native_proc(
        &mut self,
        type_id: u32,
        name: &'static str,
        override_index: usize,
    ) -> Option<u32> {
        let key = (type_id, name, override_index);
        if let Some(resolved) = self.native_proc_cache.get(&key) {
            return *resolved;
        }
        let resolved = self.runtime.resolve_proc(type_id, name, override_index);
        self.native_proc_cache.insert(key, resolved);
        resolved
    }

    fn native_parent_proc(
        &mut self,
        type_id: u32,
        current_proc: u32,
        name: &'static str,
    ) -> Option<u32> {
        let key = (type_id, current_proc, name);
        if let Some(resolved) = self.native_parent_proc_cache.get(&key) {
            return *resolved;
        }
        let resolved = self
            .runtime
            .resolve_parent_proc(type_id, current_proc, name);
        self.native_parent_proc_cache.insert(key, resolved);
        resolved
    }

    fn multiz_connection(&self, z: u32, above: bool) -> bool {
        let dimensions = self.world_dimensions();
        if (above && (z < 1 || z >= dimensions[2])) || (!above && (z < 2 || z > dimensions[2])) {
            return false;
        }
        let DmValue::Entity(globals) = self.global_vars.get(&DmValue::String("GLOB".into())) else {
            return false;
        };
        let Ok(DmValue::List(levels) | DmValue::AssociativeList(levels)) =
            self.load_field(globals, "z_levels")
        else {
            return false;
        };
        let index = if above { z } else { z - 1 };
        let value =
            (index <= levels.len() as u32).then(|| levels.get(&DmValue::Number(index as f64)));
        value.as_ref().is_some_and(DmValue::truthy)
    }

    fn connected_vertical_turf(&self, value: &DmValue, above: bool) -> Result<DmValue, EcsVmError> {
        let DmValue::Entity(entity) = value else {
            return Ok(DmValue::Null);
        };
        let Some(turf) = self.containing_turf(*entity)? else {
            return Ok(DmValue::Null);
        };
        let Some(position) = self.world.get::<crate::map_loader::MapPosition>(turf) else {
            return Ok(DmValue::Null);
        };
        if !self.multiz_connection(position.z, above) {
            return Ok(DmValue::Null);
        }
        let z = if above {
            position.z + 1
        } else {
            position.z - 1
        };
        Ok(self
            .locate_turf(position.x, position.y, z)
            .map(DmValue::Entity)
            .unwrap_or(DmValue::Null))
    }

    pub(super) fn advance_deferred_lattice_overlays(&mut self, now: u64) {
        let due_ticks = self
            .deferred_lattice_overlays
            .range(..=now)
            .map(|(&tick, _)| tick)
            .collect::<Vec<_>>();
        let due = due_ticks
            .into_iter()
            .flat_map(|tick| {
                self.deferred_lattice_overlays
                    .remove(&tick)
                    .into_iter()
                    .flatten()
            })
            .collect::<BTreeSet<_>>();
        let ResolvedTypeQuery::Type(lattice_type) = self.native_type("/obj/structure/lattice")
        else {
            return;
        };
        let ResolvedTypeQuery::Type(space_type) = self.native_type("/turf/space") else {
            return;
        };
        for lattice in due {
            if self.world.get_entity(lattice).is_err() {
                continue;
            }
            let _ = self.store_field(lattice, "overlays", DmValue::Null);
            let mut direction_sum = 0_i32;
            for direction in [1_i32, 2, 4, 8] {
                let adjacent = match self.get_step(DmValue::Entity(lattice), direction) {
                    Ok(DmValue::Entity(turf)) => turf,
                    _ => continue,
                };
                let has_lattice = self
                    .world
                    .get::<crate::map_loader::DmContents>(adjacent)
                    .is_some_and(|contents| {
                        contents.0.iter().any(|entity| {
                            self.world
                                .get::<crate::DmIdentity>(*entity)
                                .is_some_and(|identity| {
                                    self.runtime.is_subtype(identity.type_id, lattice_type)
                                })
                        })
                    });
                let adjacent_is_space = self
                    .world
                    .get::<crate::DmIdentity>(adjacent)
                    .is_some_and(|identity| self.runtime.is_subtype(identity.type_id, space_type));
                if has_lattice || !adjacent_is_space {
                    direction_sum += direction;
                }
            }
            let _ = self.store_field(
                lattice,
                "icon_state",
                DmValue::String(format!("lattice{direction_sum}")),
            );
        }
    }

    /// `/turf/multiz_turf_new` is exactly a SEND_SIGNAL call. A missing
    /// listener makes that call a DM-level no-op, so the root turf initializer
    /// can stay on its native straight-line path even on connected z-levels.
    fn multiz_new_is_noop(&self, turf: Entity, above: bool) -> Result<bool, EcsVmError> {
        let started = (*NATIVE_TRACE_ENABLED
            .get_or_init(|| std::env::var_os("RUSTYDREAM_NATIVE_TRACE").is_some()))
        .then(std::time::Instant::now);
        let result = (|| {
            let connected = self.connected_vertical_turf(&DmValue::Entity(turf), above)?;
            let DmValue::Entity(target) = connected else {
                return Ok(true);
            };
            match self.load_field(target, "_listen_lookup")? {
                DmValue::Null => Ok(true),
                DmValue::List(lookup) | DmValue::AssociativeList(lookup) => Ok(matches!(
                    lookup.get(&DmValue::String("turf_multiz_new".into())),
                    DmValue::Null
                )),
                _ => Ok(false),
            }
        })();
        if let Some(started) = started {
            MULTIZ_NOOP_NANOS.fetch_add(
                started.elapsed().as_nanos().min(u64::MAX as u128) as u64,
                Ordering::Relaxed,
            );
            MULTIZ_NOOP_CALLS.fetch_add(1, Ordering::Relaxed);
        }
        result
    }

    fn signal_is_noop(&self, target: Entity, signal: &str) -> Result<bool, EcsVmError> {
        match self.load_field(target, "_listen_lookup")? {
            DmValue::Null => Ok(true),
            DmValue::List(lookup) | DmValue::AssociativeList(lookup) => Ok(matches!(
                lookup.get(&DmValue::String(signal.into())),
                DmValue::Null
            )),
            _ => Ok(false),
        }
    }

    /// Store a field whose old and new values are guaranteed by the guarded
    /// DM branch to be numeric. Scalar values cannot add or remove persistent
    /// entity/list references, so the general reference-accounting reloads
    /// are unnecessary on these dominant initialization paths.
    fn store_number_field(
        &mut self,
        entity: Entity,
        name: &str,
        value: f64,
    ) -> Result<(), EcsVmError> {
        self.store_field_untracked(entity, name, DmValue::Number(value))
    }

    pub(crate) fn construct_regex(&mut self, arguments: &[DmValue]) -> Result<DmValue, EcsVmError> {
        let mut conversion = NativeConversion::default();
        let native_arguments = arguments
            .iter()
            .map(|value| dm_to_native(&self.world, value, &mut conversion))
            .collect::<Result<Vec<_>, _>>()?;
        let mut host = EcsNativeHost {
            runtime: self.runtime.as_ref(),
            random_state: &mut self.random_state,
            world: &mut self.world,
            object_error: None,
        };
        let result =
            core::regex(&mut host, &native_arguments).map_err(|error| EcsVmError::Native {
                name: "regex".into(),
                message: error.to_string(),
            })?;
        if let Some(error) = host.object_error {
            return Err(error);
        }
        drop(host);
        native_to_dm(&self.world, result, &conversion)
    }

    fn ensure_native_regex(&mut self, entity: Entity) -> Result<(), EcsVmError> {
        if self.world.get::<NativeRegex>(entity).is_some() {
            return Ok(());
        }
        let construction = match self.world.get::<NativeStartupObject>(entity) {
            Some(NativeStartupObject(StartupObject::Regex(construction))) => construction.clone(),
            _ => return Err(EcsVmError::InvalidEntity(entity)),
        };
        let regex =
            RegexObject::compile(&construction, RegexLimits::default()).map_err(|error| {
                EcsVmError::Native {
                    name: "regex".into(),
                    message: error.to_string(),
                }
            })?;
        self.world.entity_mut(entity).insert(NativeRegex(regex));
        Ok(())
    }

    pub(crate) fn execute_regex_method(
        &mut self,
        entity: Entity,
        name: &str,
        arguments: &[DmValue],
    ) -> Result<Option<DmValue>, EcsVmError> {
        if !matches!(
            self.world.get::<NativeStartupObject>(entity),
            Some(NativeStartupObject(StartupObject::Regex(_)))
        ) {
            return Ok(None);
        }
        self.ensure_native_regex(entity)?;
        let text = |index: usize| match arguments.get(index) {
            Some(DmValue::String(value)) => Ok(value.as_str()),
            _ => Err(EcsVmError::Native {
                name: format!("regex.{name}"),
                message: format!("argument {} must be text", index + 1),
            }),
        };
        let position = |index: usize| match arguments.get(index) {
            Some(DmValue::Number(value)) if value.is_finite() && *value >= 1.0 => {
                Some(*value as usize)
            }
            _ => None,
        };
        let regex = &mut self.world.get_mut::<NativeRegex>(entity).unwrap().0;
        let value = match name {
            "Find" => DmValue::Number(
                regex
                    .find(text(0)?, position(1), position(2))
                    .map_err(|error| EcsVmError::Native {
                        name: "regex.Find".into(),
                        message: error.to_string(),
                    })?
                    .then(|| regex.state().index as f64)
                    .unwrap_or(0.0),
            ),
            "Replace" => DmValue::String(
                regex
                    .replace(text(0)?, text(1)?)
                    .map_err(|error| EcsVmError::Native {
                        name: "regex.Replace".into(),
                        message: error.to_string(),
                    })?
                    .text,
            ),
            _ => return Ok(None),
        };
        Ok(Some(value))
    }

    pub(crate) fn regex_find_in_text(
        &mut self,
        entity: Entity,
        input: &str,
        start: Option<usize>,
        end: Option<usize>,
    ) -> Result<Option<usize>, EcsVmError> {
        self.ensure_native_regex(entity)?;
        let regex = &mut self.world.get_mut::<NativeRegex>(entity).unwrap().0;
        let result = regex
            .find(input, start, end)
            .map(|found| found.then_some(regex.state().index))
            .map_err(|error| EcsVmError::Native {
                name: "findtext".into(),
                message: error.to_string(),
            });
        result
    }

    /// Execute `/regex/Find` without first cloning its input out of the MIR
    /// value slots. Map readers routinely search a multi-megabyte DMM string
    /// hundreds of times, so materializing ordinary call arguments here would
    /// otherwise copy the complete map on every match.
    pub(crate) fn execute_regex_find_borrowed(
        &mut self,
        entity: Entity,
        input: &str,
        start: Option<usize>,
        end: Option<usize>,
    ) -> Result<Option<DmValue>, EcsVmError> {
        if !matches!(
            self.world.get::<NativeStartupObject>(entity),
            Some(NativeStartupObject(StartupObject::Regex(_)))
        ) {
            return Ok(None);
        }
        let found = self.regex_find_in_text(entity, input, start, end)?;
        Ok(Some(DmValue::Number(found.unwrap_or(0) as f64)))
    }

    fn clone_cached_turf_gas(&mut self, source: Entity) -> Result<DmValue, EcsVmError> {
        let type_id = self
            .world
            .get::<crate::DmIdentity>(source)
            .ok_or(EcsVmError::InvalidEntity(source))?
            .type_id;
        let destination = self.allocate(type_id)?;
        let result = (|| {
            self.store_field(destination, "reaction_results", DmValue::list(Vec::new()))?;
            let runtime = Arc::clone(&self.runtime);
            runtime.external_call(
                &mut self.world,
                "verdigris",
                "byond:register_gasmixture_hook_ffi",
                vec![DmValue::Entity(destination)],
            )?;
            runtime.external_call(
                &mut self.world,
                "verdigris",
                "byond:copy_from_hook_ffi",
                vec![DmValue::Entity(destination), DmValue::Entity(source)],
            )?;
            Ok(DmValue::Entity(destination))
        })();
        match result {
            Ok(value) => Ok(value),
            Err(error) => {
                let _ = self.delete(destination);
                Err(error)
            }
        }
    }

    pub(crate) fn execute_native(
        &mut self,
        procedure_id: u32,
        arguments: &[DmValue],
        source: Option<Entity>,
        active_frames: &[crate::ExecutionFrame],
    ) -> Result<Option<DmValue>, EcsVmError> {
        crate::trace_procedure_call("native", procedure_id, arguments);
        if !is_native_stub(self.procedure(procedure_id)?) {
            let tagged_arguments = arguments
                .iter()
                .map(|value| self.native_scalar_value(value))
                .collect::<Option<Vec<_>>>();
            if let Some(arguments) = tagged_arguments {
                let mut native_fuel = usize::MAX;
                if let rustydream_jit::NativePoll::Complete(value) =
                    self.native_tier
                        .poll_values(procedure_id, &arguments, &mut native_fuel)
                {
                    self.record_invocation(procedure_id);
                    return self.materialize_native_value(value).map(Some);
                }
            }
        }
        let procedure = self.procedure(procedure_id)?;
        let procedure_name = procedure.name.clone();
        let procedure_argument_count = procedure.argument_count;
        let procedure_is_native_stub = is_native_stub(procedure);
        let initatom_attempt = (procedure_name == "InitAtom")
            .then(|| INITATOM_NATIVE_ATTEMPTS.fetch_add(1, Ordering::Relaxed) + 1);
        let initatom_started = (initatom_attempt.is_some()
            && *NATIVE_TRACE_ENABLED
                .get_or_init(|| std::env::var_os("RUSTYDREAM_NATIVE_TRACE").is_some()))
        .then(std::time::Instant::now);
        let native_started = (*NATIVE_TRACE_ENABLED
            .get_or_init(|| std::env::var_os("RUSTYDREAM_NATIVE_TRACE").is_some()))
        .then(std::time::Instant::now);
        if *NATIVE_TRACE_ENABLED
            .get_or_init(|| std::env::var_os("RUSTYDREAM_NATIVE_TRACE").is_some())
        {
            let call = NATIVE_TRACE_CALLS.fetch_add(1, Ordering::Relaxed) + 1;
            if call <= 200 || call.is_multiple_of(100_000) {
                eprintln!(
                    "NATIVE_TRACE call={call} procedure={procedure_id} name={} source={source:?}",
                    procedure_name
                );
            }
            if let Some(attempts) = initatom_attempt
                && (attempts <= 20 || attempts.is_multiple_of(10_000))
            {
                eprintln!(
                    "INITATOM_NATIVE attempts={attempts} hits={}",
                    INITATOM_NATIVE_HITS.load(Ordering::Relaxed)
                );
            }
        }
        // CHOMP's exact lattice overlay proc is a `spawn(1)` wrapper around a
        // deterministic cardinal-neighbor calculation. Initialization calls
        // it once for the lattice and again for every adjacent lattice, which
        // otherwise creates a very large population of one-tick MIR fibers.
        // Coalesce identical due-tick work while retaining the deferred
        // boundary and exact virtual-dispatch guard.
        if procedure_name == "updateOverlays"
            && arguments.is_empty()
            && let Some(lattice) = source
            && let Some(identity) = self.world.get::<crate::DmIdentity>(lattice).copied()
            && let ResolvedTypeQuery::Type(lattice_type) =
                self.native_type("/obj/structure/lattice")
            && self.native_proc(lattice_type, "updateOverlays", 0) == Some(procedure_id)
            && self.native_proc(identity.type_id, "updateOverlays", 0) == Some(procedure_id)
        {
            let due = self.scheduler_tick().saturating_add(1);
            self.deferred_lattice_overlays
                .entry(due)
                .or_default()
                .insert(lattice);
            return Ok(Some(DmValue::Null));
        }
        // Map-load InitAtom is a very small wrapper around the dynamically
        // dispatched Initialize call, but executing that wrapper in MIR for
        // hundreds of thousands of ordinary space turfs dominates CHOMP's
        // startup. Collapse only the exact no-listener, non-template, normal
        // result path. Any signal listener, late/qdel hint, customized
        // initializer not covered by a native, or deletion state falls back
        // to the resumable MIR implementation.
        if procedure_name == "InitAtom"
            && arguments.len() >= 3
            && let Some(atoms_subsystem) = source
            && let Some(subsystem_identity) = self
                .world
                .get::<crate::DmIdentity>(atoms_subsystem)
                .copied()
            && let ResolvedTypeQuery::Type(atoms_subsystem_type) =
                self.native_type("/datum/controller/subsystem/atoms")
            && self.native_proc(atoms_subsystem_type, "InitAtom", 0) == Some(procedure_id)
            && self.native_proc(subsystem_identity.type_id, "InitAtom", 0) == Some(procedure_id)
            && let DmValue::Entity(atom) = arguments[0]
            && !arguments[1].truthy()
            && let DmValue::List(initialize_arguments)
            | DmValue::AssociativeList(initialize_arguments) = &arguments[2]
            && matches!(
                self.load_field(atom, "gc_destroyed")?,
                DmValue::Null | DmValue::Number(0.0)
            )
            && self.signal_is_noop(atom, "atom_init_success")?
            && let DmValue::Entity(signal_controller) =
                self.global_vars.get(&DmValue::String("SSdcs".into()))
            && self.signal_is_noop(signal_controller, "!atom_after_post_init")?
            && let location = self.load_field(atom, "loc")?
            && match location {
                DmValue::Null => true,
                DmValue::Entity(location) => {
                    self.signal_is_noop(location, "atom_init_success_on")?
                }
                _ => false,
            }
            && let Some(identity) = self.world.get::<crate::DmIdentity>(atom).copied()
            && let Some(initialize) = self.native_proc(identity.type_id, "Initialize", 0)
        {
            let attempts = initatom_attempt.expect("InitAtom branch records an attempt");
            let initialize_arguments = initialize_arguments.values();
            let initialize_started = initatom_started.map(|_| std::time::Instant::now());
            let native_result =
                self.execute_native(initialize, &initialize_arguments, Some(atom), active_frames)?;
            let timing =
                initatom_started
                    .zip(initialize_started)
                    .map(|(started, initialize_started)| {
                        (
                            initialize_started.duration_since(started),
                            initialize_started.elapsed(),
                        )
                    });
            if let Some(result) = native_result
                && matches!(result, DmValue::Null | DmValue::Number(0.0))
                && matches!(
                    self.load_field(atom, "gc_destroyed")?,
                    DmValue::Null | DmValue::Number(0.0)
                )
                && matches!(self.load_field(atom, "flags")?, DmValue::Number(flags) if flags as i64 & (1_i64 << 23) != 0)
            {
                let hits = INITATOM_NATIVE_HITS.fetch_add(1, Ordering::Relaxed) + 1;
                if let Some((guard_elapsed, initialize_elapsed)) = timing {
                    INITATOM_GUARD_NANOS.fetch_add(
                        guard_elapsed.as_nanos().min(u64::MAX as u128) as u64,
                        Ordering::Relaxed,
                    );
                    INITATOM_INITIALIZE_NANOS.fetch_add(
                        initialize_elapsed.as_nanos().min(u64::MAX as u128) as u64,
                        Ordering::Relaxed,
                    );
                }
                if let Some(started) = initatom_started {
                    INITATOM_NATIVE_NANOS.fetch_add(
                        started.elapsed().as_nanos().min(u64::MAX as u128) as u64,
                        Ordering::Relaxed,
                    );
                }
                if *NATIVE_TRACE_ENABLED
                    .get_or_init(|| std::env::var_os("RUSTYDREAM_NATIVE_TRACE").is_some())
                    && (hits <= 20 || hits.is_multiple_of(10_000))
                {
                    eprintln!(
                        "INITATOM_NATIVE hits={hits} attempts={attempts} average_us={} guard_us={} initialize_us={} space_guard_us={} space_body_us={} space_parent_us={} open_guard_us={} open_gas_us={} open_air_store_us={} open_turf_parent_us={} multiz_us={} atom={atom:?} type={:?}",
                        INITATOM_NATIVE_NANOS.load(Ordering::Relaxed) / hits / 1_000,
                        INITATOM_GUARD_NANOS.load(Ordering::Relaxed) / hits / 1_000,
                        INITATOM_INITIALIZE_NANOS.load(Ordering::Relaxed) / hits / 1_000,
                        SPACE_GUARD_NANOS.load(Ordering::Relaxed)
                            / SPACE_NATIVE_HITS.load(Ordering::Relaxed).max(1)
                            / 1_000,
                        SPACE_BODY_NANOS.load(Ordering::Relaxed)
                            / SPACE_NATIVE_HITS.load(Ordering::Relaxed).max(1)
                            / 1_000,
                        SPACE_PARENT_NANOS.load(Ordering::Relaxed)
                            / SPACE_NATIVE_HITS.load(Ordering::Relaxed).max(1)
                            / 1_000,
                        OPEN_GUARD_NANOS.load(Ordering::Relaxed)
                            / OPEN_NATIVE_HITS.load(Ordering::Relaxed).max(1)
                            / 1_000,
                        OPEN_GAS_NANOS.load(Ordering::Relaxed)
                            / OPEN_NATIVE_HITS.load(Ordering::Relaxed).max(1)
                            / 1_000,
                        OPEN_AIR_STORE_NANOS.load(Ordering::Relaxed)
                            / OPEN_NATIVE_HITS.load(Ordering::Relaxed).max(1)
                            / 1_000,
                        OPEN_TURF_PARENT_NANOS.load(Ordering::Relaxed)
                            / OPEN_NATIVE_HITS.load(Ordering::Relaxed).max(1)
                            / 1_000,
                        MULTIZ_NOOP_NANOS.load(Ordering::Relaxed)
                            / MULTIZ_NOOP_CALLS.load(Ordering::Relaxed).max(1)
                            / 1_000,
                        self.runtime.type_path(identity.type_id)
                    );
                }
                return Ok(Some(DmValue::Number(0.0)));
            }
        }
        // SS13 codebases conventionally implement this hot spatial helper in
        // DM. Its observable contract maps directly onto the ECS containment
        // model, while interpreting the nested world/area loops costs millions
        // of instructions during world/New. Keep stable area and contents
        // order so callers see the same list ordering as the DM implementation.
        if procedure_name == "get_area_turfs"
            && procedure_argument_count == 1
            && arguments.len() == 1
        {
            let expected = match &arguments[0] {
                DmValue::Type(type_id) => Some(*type_id),
                DmValue::Entity(entity) => self
                    .world
                    .get::<crate::DmIdentity>(*entity)
                    .map(|identity| identity.type_id),
                DmValue::TypePath(path) | DmValue::String(path) => match self
                    .runtime
                    .resolve_type_query(&TypeQuery::Path(path.clone()))
                {
                    rustydream_native_core::ResolvedTypeQuery::Type(type_id) => Some(type_id),
                    _ => None,
                },
                DmValue::Null | DmValue::Number(0.0) => return Ok(Some(DmValue::Null)),
                _ => None,
            };
            let mut turfs = Vec::new();
            if let Some(expected) = expected {
                let mut areas = self.world.query::<(
                    &crate::DmIdentity,
                    &crate::map_loader::AreaCells,
                    &crate::map_loader::DmContents,
                )>();
                for (identity, cells, contents) in areas.iter(&self.world) {
                    if cells.0.is_empty() || !self.runtime.is_subtype(identity.type_id, expected) {
                        continue;
                    }
                    turfs.extend(contents.0.iter().copied().filter_map(|entity| {
                        matches!(
                            self.world.get::<crate::map_loader::MapObjectKind>(entity),
                            Some(crate::map_loader::MapObjectKind::Turf)
                        )
                        .then_some(DmValue::Entity(entity))
                    }));
                }
            }
            return Ok(Some(DmValue::list(turfs)));
        }
        if procedure_name == "HasAbove" && arguments.len() == 1 {
            let z = integer_argument(arguments.first(), 0).max(0) as u32;
            return Ok(Some(DmValue::Number(
                self.multiz_connection(z, true) as u8 as f64
            )));
        }
        if procedure_name == "HasBelow" && arguments.len() == 1 {
            let z = integer_argument(arguments.first(), 0).max(0) as u32;
            return Ok(Some(DmValue::Number(
                self.multiz_connection(z, false) as u8 as f64,
            )));
        }
        if procedure_name == "GetAbove" && arguments.len() == 1 {
            return Ok(Some(self.connected_vertical_turf(&arguments[0], true)?));
        }
        if procedure_name == "GetBelow" && arguments.len() == 1 {
            return Ok(Some(self.connected_vertical_turf(&arguments[0], false)?));
        }
        // Signal registration is pervasive during SS13 atom initialization.
        // The ordinary root /datum implementation only builds two nested
        // associative lists and the target's reverse-listener lookup.  Fuse
        // that exact implementation when its state is well formed.  Legacy
        // list-form signals and accidental non-override replacements retain
        // MIR execution because those branches emit DM-visible diagnostics.
        if procedure_name == "RegisterSignal"
            && arguments.len() == 4
            && let Some(listener) = source
            && let ResolvedTypeQuery::Type(datum_type) = self
                .runtime
                .resolve_type_query(&TypeQuery::Path("/datum".into()))
            && self.runtime.resolve_proc(datum_type, "RegisterSignal", 0) == Some(procedure_id)
            && let DmValue::Entity(target) = arguments[0]
            && !matches!(arguments[1], DmValue::List(_) | DmValue::AssociativeList(_))
        {
            if self.load_field(listener, "gc_destroyed")?.truthy()
                || self.load_field(target, "gc_destroyed")?.truthy()
            {
                return Ok(Some(DmValue::Null));
            }

            let listener_procs_value = self.load_field(listener, "_signal_procs")?;
            let (listener_procs, install_listener_procs) = match listener_procs_value {
                DmValue::Null => (DmList::new(Vec::new()), true),
                DmValue::List(list) | DmValue::AssociativeList(list) => (list, false),
                _ => return Ok(None),
            };
            let target_key = DmValue::Entity(target);
            let target_procs_value = listener_procs.get(&target_key);
            let (target_procs, install_target_procs) = match target_procs_value {
                DmValue::Null => (DmList::new(Vec::new()), true),
                DmValue::List(list) | DmValue::AssociativeList(list) => (list, false),
                _ => return Ok(None),
            };
            let signal = arguments[1].clone();
            let existing = target_procs.get(&signal);
            if existing.truthy() && !arguments[3].truthy() {
                return Ok(None);
            }

            let lookup_value = self.load_field(target, "_listen_lookup")?;
            let (lookup, install_lookup) = match lookup_value {
                DmValue::Null => (DmList::new(Vec::new()), true),
                DmValue::List(list) | DmValue::AssociativeList(list) => (list, false),
                _ => return Ok(None),
            };
            let looked_up = lookup.get(&signal);
            match &looked_up {
                DmValue::Null
                | DmValue::Entity(_)
                | DmValue::List(_)
                | DmValue::AssociativeList(_) => {}
                _ => return Ok(None),
            }

            if install_listener_procs {
                self.store_field(
                    listener,
                    "_signal_procs",
                    DmValue::AssociativeList(listener_procs.clone()),
                )?;
            }
            if install_target_procs {
                listener_procs.set(target_key, DmValue::AssociativeList(target_procs.clone()))?;
            }
            target_procs.set(signal.clone(), arguments[2].clone())?;

            if install_lookup {
                self.store_field(
                    target,
                    "_listen_lookup",
                    DmValue::AssociativeList(lookup.clone()),
                )?;
            }
            match looked_up {
                DmValue::Null => lookup.set(signal, DmValue::Entity(listener))?,
                DmValue::Entity(previous) => lookup.set(
                    signal,
                    DmValue::list(vec![DmValue::Entity(previous), DmValue::Entity(listener)]),
                )?,
                DmValue::List(list) | DmValue::AssociativeList(list) => {
                    list.combine(&DmValue::Entity(listener))?;
                }
                _ => unreachable!("guarded reverse-listener state changed"),
            }
            return Ok(Some(DmValue::Null));
        }
        // The exact CHOMP space initializer is a coordinate-only skybox
        // lookup followed by `/turf/open/Initialize`. Keep it as an ordinary
        // resumable call boundary (InitAtom itself remains MIR), but collapse
        // this dominant per-cell leaf when configuration and dispatch prove
        // the stock branch. Customized subtypes and starlight fall through.
        if procedure_name == "Initialize"
            && arguments.len() <= 1
            && let Some(turf) = source
            && let Some(identity) = self.world.get::<crate::DmIdentity>(turf).copied()
            && let ResolvedTypeQuery::Type(space_type) = self.native_type("/turf/space")
            && self.native_proc(space_type, "Initialize", 0) == Some(procedure_id)
            && self.native_proc(identity.type_id, "Initialize", 0) == Some(procedure_id)
            && !self.load_field(turf, "keep_sprite")?.truthy()
            && let ResolvedTypeQuery::Type(starlight_type) =
                self.native_type("/datum/config_entry/number/starlight")
            // CHOMP's CONFIG_GET macro expands to global.config.Get(...).
            && let DmValue::Entity(configuration) =
                self.global_vars.get(&DmValue::String("config".into()))
            && let DmValue::List(config_entries) | DmValue::AssociativeList(config_entries) =
                self.load_field(configuration, "entries_by_type")?
            && let DmValue::Entity(starlight_entry) =
                config_entries.get(&DmValue::Type(starlight_type))
            && matches!(
                self.load_field(starlight_entry, "protection")?,
                DmValue::Null | DmValue::Number(0.0)
            )
            && let starlight = self.load_field(starlight_entry, "config_entry_value")?
            && !starlight.truthy()
            && let (
                DmValue::Number(x),
                DmValue::Number(y),
                DmValue::Number(z),
                DmValue::Number(forced_dirs),
                DmValue::Number(edge),
            ) = (
                self.load_field(turf, "x")?,
                self.load_field(turf, "y")?,
                self.load_field(turf, "z")?,
                self.load_field(turf, "forced_dirs")?,
                self.load_field(turf, "edge")?,
            )
            && let Some(dm_world) = self.dm_world
            && let (DmValue::Number(max_x), DmValue::Number(max_y)) = (
                self.load_field(dm_world, "maxx")?,
                self.load_field(dm_world, "maxy")?,
            )
            && let DmValue::Entity(skybox) =
                self.global_vars.get(&DmValue::String("SSskybox".into()))
            && let Some(skybox_identity) =
                self.world.get::<crate::DmIdentity>(skybox).copied()
        {
            let body_started = native_started.map(|_| std::time::Instant::now());
            let forced_dirs = forced_dirs as i64;
            let mut edge_bits = edge as i64;
            if y == max_y || forced_dirs & 1 != 0 {
                edge_bits |= 1;
            } else if y == 1.0 || forced_dirs & 2 != 0 {
                edge_bits |= 2;
            }
            if x == 1.0 || forced_dirs & 8 != 0 {
                edge_bits |= 8;
            } else if x == max_x || forced_dirs & 4 != 0 {
                edge_bits |= 4;
            }
            self.store_number_field(turf, "edge", edge_bits as f64)?;

            let (cache_name, key) = if edge_bits != 0 {
                ("mapedge_cache", DmValue::String(edge_bits.to_string()))
            } else {
                let x = x as i64;
                let y = y as i64;
                let z = z as i64;
                // DM bitwise operators use an unsigned 24-bit word. Using
                // Rust's signed 64-bit `!` produces a negative cache key and
                // forces every ordinary space turf back through MIR.
                let mask = (1_i64 << 24) - 1;
                let product_not = (!(x * y)) & mask;
                let dust = (((x + y) & mask) ^ ((product_not + z) & mask)) % 25;
                ("dust_cache", DmValue::String(dust.to_string()))
            };
            let cache = self.load_type_global(skybox_identity.type_id, cache_name)?;
            let appearance = match cache {
                DmValue::List(cache) | DmValue::AssociativeList(cache) => cache.get(&key),
                _ => return Ok(None),
            };
            if matches!(appearance, DmValue::Null) {
                return Ok(None);
            }
            self.store_field(turf, "appearance", appearance)?;

            let parent_started = native_started.map(|_| std::time::Instant::now());
            let Some(parent_initialize) =
                self.native_parent_proc(identity.type_id, procedure_id, "Initialize")
            else {
                return Ok(None);
            };
            let Some(result) =
                self.execute_native(parent_initialize, arguments, Some(turf), active_frames)?
            else {
                return Ok(None);
            };
            if let (Some(native_started), Some(body_started), Some(parent_started)) =
                (native_started, body_started, parent_started)
            {
                SPACE_GUARD_NANOS.fetch_add(
                    body_started
                        .duration_since(native_started)
                        .as_nanos()
                        .min(u64::MAX as u128) as u64,
                    Ordering::Relaxed,
                );
                SPACE_BODY_NANOS.fetch_add(
                    parent_started
                        .duration_since(body_started)
                        .as_nanos()
                        .min(u64::MAX as u128) as u64,
                    Ordering::Relaxed,
                );
                SPACE_PARENT_NANOS.fetch_add(
                    parent_started.elapsed().as_nanos().min(u64::MAX as u128) as u64,
                    Ordering::Relaxed,
                );
                SPACE_NATIVE_HITS.fetch_add(1, Ordering::Relaxed);
            }
            return Ok(Some(result));
        }
        // Fuse the exact /turf/open layer for the ordinary airless/default
        // branch used by space. Gas allocation still goes through the existing
        // Auxmos-backed create_gas_mixture intrinsic and the exact /turf parent
        // intrinsic executes afterward, preserving DM ordering.
        if procedure_name == "Initialize"
            && let Some(turf) = source
            && let Some(identity) = self.world.get::<crate::DmIdentity>(turf).copied()
            && let ResolvedTypeQuery::Type(open_type) = self.native_type("/turf/open")
            && self.native_proc(open_type, "Initialize", 0) == Some(procedure_id)
            && self.native_proc(identity.type_id, "Initialize", 1) == Some(procedure_id)
            && !self.load_field(turf, "blocks_air")?.truthy()
            && !self.load_field(turf, "planetary_atmos")?.truthy()
            && let DmValue::Entity(air_controller) =
                self.global_vars.get(&DmValue::String("SSair".into()))
            && !self.load_field(air_controller, "initialized")?.truthy()
            && self
                .world
                .get::<crate::map_loader::DmContents>(turf)
                .is_some_and(|contents| contents.0.is_empty())
            && let ResolvedTypeQuery::Type(turf_type) = self.native_type("/turf")
            && let Some(root_is_outdoors) = self.native_proc(turf_type, "is_outdoors", 0)
            && self.native_proc(identity.type_id, "is_outdoors", 0) == Some(root_is_outdoors)
            && self.multiz_new_is_noop(turf, true)?
            && self.multiz_new_is_noop(turf, false)?
            && matches!(self.load_field(turf, "flags")?, DmValue::Number(flags) if flags as i64 & (1_i64 << 23) == 0)
            && matches!(self.load_field(turf, "flags_1")?, DmValue::Number(_))
            && !self.load_field(turf, "color")?.truthy()
            && !self.load_field(turf, "outdoors_adjacent")?.truthy()
            && !self.load_field(turf, "opacity")?.truthy()
            && !self.load_field(turf, "movement_cost")?.truthy()
            && let Some(create_gas) = self.native_proc(identity.type_id, "create_gas_mixture", 0)
            && let Some(parent_initialize) =
                self.native_parent_proc(identity.type_id, procedure_id, "Initialize")
            && self.native_proc(turf_type, "Initialize", 0) == Some(parent_initialize)
        {
            let gas_started = native_started.map(|_| std::time::Instant::now());
            let Some(air) = self.execute_native(create_gas, &[], Some(turf), active_frames)? else {
                return Ok(None);
            };
            let air_store_started = native_started.map(|_| std::time::Instant::now());
            self.store_field(turf, "air", air)?;
            let turf_parent_started = native_started.map(|_| std::time::Instant::now());
            // The guards above already prove the exact root /turf branch,
            // including empty contents, root is_outdoors dispatch, no multiz
            // listeners, scalar flags, and all branch-controlling defaults.
            // Executing its tiny body here avoids repeating those expensive
            // spatial and metadata checks through a recursive native call.
            let DmValue::Number(flags) = self.load_field(turf, "flags")? else {
                return Ok(None);
            };
            let DmValue::Number(flags_1) = self.load_field(turf, "flags_1")? else {
                return Ok(None);
            };
            self.store_number_field(turf, "flags", (flags as i64 | (1 << 23)) as f64)?;
            self.store_number_field(turf, "flags_1", (flags_1 as i64 | (1 << 5)) as f64)?;
            if self.load_field(turf, "uses_integrity")?.truthy() {
                let DmValue::Number(maximum) = self.load_field(turf, "max_integrity")? else {
                    return Ok(None);
                };
                self.store_number_field(turf, "atom_integrity", maximum)?;
            }
            self.store_number_field(
                turf,
                "luminosity",
                (!self.load_field(turf, "dynamic_lighting")?.truthy()) as u8 as f64,
            )?;
            let result = DmValue::Number(0.0);
            if let (
                Some(native_started),
                Some(gas_started),
                Some(air_store_started),
                Some(turf_parent_started),
            ) = (
                native_started,
                gas_started,
                air_store_started,
                turf_parent_started,
            ) {
                OPEN_GUARD_NANOS.fetch_add(
                    gas_started
                        .duration_since(native_started)
                        .as_nanos()
                        .min(u64::MAX as u128) as u64,
                    Ordering::Relaxed,
                );
                OPEN_GAS_NANOS.fetch_add(
                    air_store_started
                        .duration_since(gas_started)
                        .as_nanos()
                        .min(u64::MAX as u128) as u64,
                    Ordering::Relaxed,
                );
                OPEN_AIR_STORE_NANOS.fetch_add(
                    turf_parent_started
                        .duration_since(air_store_started)
                        .as_nanos()
                        .min(u64::MAX as u128) as u64,
                    Ordering::Relaxed,
                );
                OPEN_TURF_PARENT_NANOS.fetch_add(
                    turf_parent_started
                        .elapsed()
                        .as_nanos()
                        .min(u64::MAX as u128) as u64,
                    Ordering::Relaxed,
                );
                OPEN_NATIVE_HITS.fetch_add(1, Ordering::Relaxed);
            }
            return Ok(Some(result));
        }
        // The dominant CHOMP map-load case reaches the exact /turf parent
        // initializer with an empty, ordinary, non-multiz turf. Execute that
        // proven straight-line branch directly. Every branch which can call
        // user DM (Entered, coloured atoms, outdoors overrides, multiz hooks)
        // is excluded and therefore retains normal MIR dispatch.
        if procedure_name == "Initialize"
            && let Some(turf) = source
            && let Some(identity) = self.world.get::<crate::DmIdentity>(turf).copied()
            && let ResolvedTypeQuery::Type(turf_type) = self.native_type("/turf")
            && self.native_proc(turf_type, "Initialize", 0) == Some(procedure_id)
            && self
                .world
                .get::<crate::map_loader::DmContents>(turf)
                .is_some_and(|contents| contents.0.is_empty())
            && let Some(root_is_outdoors) = self.native_proc(turf_type, "is_outdoors", 0)
            && self.native_proc(identity.type_id, "is_outdoors", 0) == Some(root_is_outdoors)
            && self.multiz_new_is_noop(turf, true)?
            && self.multiz_new_is_noop(turf, false)?
        {
            let flags = self.load_field(turf, "flags")?;
            let flags_1 = self.load_field(turf, "flags_1")?;
            let color = self.load_field(turf, "color")?;
            let outdoors_adjacent = self.load_field(turf, "outdoors_adjacent")?;
            let opacity = self.load_field(turf, "opacity")?;
            let movement_cost = self.load_field(turf, "movement_cost")?;
            if let (DmValue::Number(flags), DmValue::Number(flags_1)) = (flags, flags_1)
                && (flags as i64 & (1_i64 << 23)) == 0
                && !color.truthy()
                && !outdoors_adjacent.truthy()
                && !opacity.truthy()
                && !movement_cost.truthy()
            {
                self.store_number_field(turf, "flags", (flags as i64 | (1 << 23)) as f64)?;
                self.store_number_field(turf, "flags_1", (flags_1 as i64 | (1 << 5)) as f64)?;
                if self.load_field(turf, "uses_integrity")?.truthy() {
                    let DmValue::Number(maximum) = self.load_field(turf, "max_integrity")? else {
                        return Ok(None);
                    };
                    self.store_number_field(turf, "atom_integrity", maximum)?;
                }
                let luminosity = !self.load_field(turf, "dynamic_lighting")?.truthy();
                self.store_number_field(turf, "luminosity", luminosity as u8 as f64)?;
                return Ok(Some(DmValue::Number(0.0)));
            }
        }
        // The root turf implementation is a constant FALSE. Keep the exact
        // dispatch guard: /turf/simulated overrides this with area-sensitive
        // behavior and must continue through MIR.
        if procedure_name == "is_outdoors"
            && arguments.is_empty()
            && let Some(_turf) = source
            && let ResolvedTypeQuery::Type(turf_type) = self
                .runtime
                .resolve_type_query(&TypeQuery::Path("/turf".into()))
            && self.runtime.resolve_proc(turf_type, "is_outdoors", 0) == Some(procedure_id)
        {
            return Ok(Some(DmValue::Number(0.0)));
        }
        // Preserve the exact DM setter while avoiding two interpreted calls
        // per ordinary root-outdoors turf during map initialization. Dynamic
        // dispatch is part of the guard, so /turf/simulated's area-sensitive
        // is_outdoors override continues through MIR.
        if procedure_name == "set_luminosity"
            && !arguments.is_empty()
            && arguments.len() <= 2
            && let Some(turf) = source
            && let Some(identity) = self.world.get::<crate::DmIdentity>(turf).copied()
            && let ResolvedTypeQuery::Type(turf_type) = self
                .runtime
                .resolve_type_query(&TypeQuery::Path("/turf".into()))
            && self.runtime.resolve_proc(turf_type, "set_luminosity", 0) == Some(procedure_id)
            && let Some(root_is_outdoors) = self.runtime.resolve_proc(turf_type, "is_outdoors", 0)
            && self
                .runtime
                .resolve_proc(identity.type_id, "is_outdoors", 0)
                == Some(root_is_outdoors)
        {
            let outdoors_adjacent = self.load_field(turf, "outdoors_adjacent")?.truthy();
            if outdoors_adjacent {
                let z = self.load_field(turf, "z")?;
                let DmValue::Entity(globals) =
                    self.global_vars.get(&DmValue::String("GLOB".into()))
                else {
                    return Ok(None);
                };
                let fake_sunlight_zs = self.load_field(globals, "fake_sunlight_zs")?;
                let in_fake_sunlight = match fake_sunlight_zs {
                    DmValue::List(list) | DmValue::AssociativeList(list) => list.contains(&z),
                    DmValue::Null => false,
                    _ => return Ok(None),
                };
                if in_fake_sunlight {
                    return Ok(Some(DmValue::Null));
                }
            }
            self.store_field(turf, "luminosity", arguments[0].clone())?;
            return Ok(Some(DmValue::Null));
        }
        if procedure_name == "Initialize"
            && let Some(atom) = source
            && let ResolvedTypeQuery::Type(atom_type) = self
                .runtime
                .resolve_type_query(&TypeQuery::Path("/atom".into()))
            && self.runtime.resolve_proc(atom_type, "Initialize", 0) == Some(procedure_id)
        {
            let flags = self.load_field(atom, "flags")?;
            let flags_1 = self.load_field(atom, "flags_1")?;
            let color = self.load_field(atom, "color")?;
            if let (DmValue::Number(flags), DmValue::Number(flags_1)) = (flags, flags_1)
                && (flags as i64 & (1_i64 << 23)) == 0
                && !color.truthy()
            {
                self.store_number_field(atom, "flags", (flags as i64 | (1 << 23)) as f64)?;
                self.store_number_field(atom, "flags_1", (flags_1 as i64 | (1 << 5)) as f64)?;
                if self.load_field(atom, "uses_integrity")?.truthy() {
                    let DmValue::Number(maximum) = self.load_field(atom, "max_integrity")? else {
                        return Ok(None);
                    };
                    self.store_number_field(atom, "atom_integrity", maximum)?;
                }
                return Ok(Some(DmValue::Number(0.0)));
            }
        }
        if procedure_name == "Get"
            && arguments.len() == 1
            && let Some(configuration) = source
            && let ResolvedTypeQuery::Type(configuration_type) = self
                .runtime
                .resolve_type_query(&TypeQuery::Path("/datum/controller/configuration".into()))
            && self.runtime.resolve_proc(configuration_type, "Get", 0) == Some(procedure_id)
            && let DmValue::Type(entry_type) = arguments[0]
            && self
                .runtime
                .initial_field(entry_type, "config_abstract_type")
                .as_ref()
                != Some(&DmValue::Type(entry_type))
            && let Ok(DmValue::List(entries) | DmValue::AssociativeList(entries)) =
                self.load_field(configuration, "entries_by_type")
            && let DmValue::Entity(entry) = entries.get(&DmValue::Type(entry_type))
            && matches!(
                self.load_field(entry, "protection"),
                Ok(DmValue::Null | DmValue::Number(0.0))
            )
        {
            return Ok(Some(self.load_field(entry, "config_entry_value")?));
        }
        if procedure_name == "create_gas_mixture"
            && arguments.is_empty()
            && let Some(turf) = source
            && let Some(identity) = self.world.get::<crate::DmIdentity>(turf).copied()
            && let (Ok(gas_string), Ok(temperature)) = (
                self.load_field(turf, "initial_gas_mix"),
                self.load_field(turf, "temperature"),
            )
            && self
                .runtime
                .initial_field(identity.type_id, "temperature")
                .as_ref()
                == Some(&temperature)
            && self
                .runtime
                .parent_type_id(identity.type_id)
                .and_then(|parent| self.runtime.initial_field(parent, "temperature"))
                .as_ref()
                == Some(&temperature)
            && let ResolvedTypeQuery::Type(gas_type) = self
                .runtime
                .resolve_type_query(&TypeQuery::Path("/datum/gas_mixture/turf".into()))
            && let DmValue::Entity(controller) =
                self.global_vars.get(&DmValue::String("SSair".into()))
            && let Ok(DmValue::List(cache) | DmValue::AssociativeList(cache)) =
                self.load_field(controller, "strings_to_mix")
        {
            let gas_type = DmValue::Type(gas_type);
            let key = DmValue::String(format!(
                "{}-{}",
                self.stringify(&gas_string),
                self.stringify(&gas_type)
            ));
            if let DmValue::Entity(cached) = cache.get(&key)
                && let Some(cached_identity) = self.world.get::<crate::DmIdentity>(cached).copied()
                && self.runtime.type_path(cached_identity.type_id).as_deref()
                    == Some("/datum/gas_mixture/turf")
                && self
                    .runtime
                    .initializer(cached_identity.type_id)
                    .is_none_or(|initializer| self.procedure(initializer).is_ok_and(is_native_stub))
            {
                return Ok(Some(self.clone_cached_turf_gas(cached)?));
            }
        }
        if procedure_name == "parse_gas_string"
            && arguments.len() == 2
            && let Some(controller) = source
            && let Ok(DmValue::List(cache) | DmValue::AssociativeList(cache)) =
                self.load_field(controller, "strings_to_mix")
        {
            let key = DmValue::String(format!(
                "{}-{}",
                self.stringify(&arguments[0]),
                self.stringify(&arguments[1])
            ));
            if let DmValue::Entity(cached) = cache.get(&key)
                && let Some(identity) = self.world.get::<crate::DmIdentity>(cached).copied()
                && self.runtime.type_path(identity.type_id).as_deref()
                    == Some("/datum/gas_mixture/turf")
                && self
                    .runtime
                    .initializer(identity.type_id)
                    .is_none_or(|initializer| self.procedure(initializer).is_ok_and(is_native_stub))
            {
                return Ok(Some(self.clone_cached_turf_gas(cached)?));
            }
        }
        // CHOMP's turf atmosphere cache returns `cached.copy()` hundreds of
        // thousands of times during map initialization. The exact turf gas
        // subtype inherits the base New/copy implementation: allocate the
        // generated datum defaults, create its reaction-results list,
        // register it in Auxmos, then copy the arena state. Cache misses and
        // overridden gas types continue through MIR.
        if procedure_name == "copy"
            && arguments.is_empty()
            && let Some(source) = source
            && let Some(identity) = self.world.get::<crate::DmIdentity>(source).copied()
            && self.runtime.type_path(identity.type_id).as_deref()
                == Some("/datum/gas_mixture/turf")
            && self
                .runtime
                .initializer(identity.type_id)
                .is_none_or(|initializer| self.procedure(initializer).is_ok_and(is_native_stub))
        {
            return Ok(Some(self.clone_cached_turf_gas(source)?));
        }
        // SS13 overlay controllers route the overwhelmingly common case—one
        // or more already-materialized appearance/image objects, without a
        // priority layer—through several DM wrapper procedures. Its observable
        // operation is an identity-preserving union into atom.overlays. Keep
        // strings, icons/resources, null filtering and priority bookkeeping in
        // MIR, where build_appearance_list performs their conversions.
        if procedure_name == "add_overlay"
            && let Some(source) = source
            && arguments.get(1).is_none_or(|priority| !priority.truthy())
            && let Some(additions) = arguments.first()
        {
            let values = match additions {
                DmValue::Entity(_) => Some(vec![additions.clone()]),
                DmValue::List(list) | DmValue::AssociativeList(list) => {
                    let values = list.values();
                    values
                        .iter()
                        .all(|value| matches!(value, DmValue::Entity(_)))
                        .then_some(values)
                }
                _ => None,
            };
            if let Some(values) = values
                && let Ok(DmValue::List(overlays) | DmValue::AssociativeList(overlays)) =
                    self.load_field(source, "overlays")
            {
                overlays.combine(&DmValue::list(values))?;
                return Ok(Some(DmValue::Null));
            }
        }
        // Intercom initialization materializes a stable disk of turfs around
        // the radio. DM's nested locate() loops are especially expensive on a
        // large map, while the ECS already owns the identical coordinate
        // index. Preserve DM's x-major/y-minor insertion order and both its
        // inner-box and circular inclusion tests.
        if procedure_name == "update_broadcast_tiles"
            && arguments.is_empty()
            && let Some(intercom) = source
            && let Some(identity) = self.world.get::<crate::DmIdentity>(intercom).copied()
            && let ResolvedTypeQuery::Type(intercom_type) =
                self.native_type("/obj/item/radio/intercom")
            && self.native_proc(intercom_type, "update_broadcast_tiles", 0) == Some(procedure_id)
            && self.native_proc(identity.type_id, "update_broadcast_tiles", 0) == Some(procedure_id)
        {
            let Some(turf) = self.containing_turf(intercom)? else {
                return Ok(Some(DmValue::Null));
            };
            let Some(position) = self
                .world
                .get::<crate::map_loader::MapPosition>(turf)
                .copied()
            else {
                return Ok(Some(DmValue::Null));
            };
            let range = match self.load_field(intercom, "canhear_range")? {
                DmValue::Number(value) => value.max(0.0),
                _ => 0.0,
            };
            let inner = range * std::f64::consts::FRAC_1_SQRT_2;
            let start_x = (position.x as f64 - range).max(0.0) as i64;
            let end_x = (position.x as f64 + range) as i64;
            let start_y = (position.y as f64 - range).max(0.0) as i64;
            let end_y = (position.y as f64 + range) as i64;
            let mut output = Vec::new();
            for x in start_x..=end_x {
                for y in start_y..=end_y {
                    let dx = (position.x as i64 - x).unsigned_abs() as f64;
                    let dy = (position.y as i64 - y).unsigned_abs() as f64;
                    if (dx < inner || dy < inner || dx.hypot(dy) <= range)
                        && let Some(candidate) = self.locate_turf(x as u32, y as u32, position.z)
                    {
                        output.push(DmValue::Entity(candidate));
                    }
                }
            }
            self.store_field(intercom, "broadcast_tiles", DmValue::list(output))?;
            return Ok(Some(DmValue::Null));
        }
        if !procedure_is_native_stub {
            return Ok(None);
        }
        let name = native_name(&procedure_name).to_owned();
        match name.as_str() {
            "time2text" if (1..=3).contains(&arguments.len()) => {
                use chrono::{TimeZone, Utc};
                let deciseconds = match arguments.first() {
                    Some(DmValue::Number(value)) => *value,
                    _ => 0.0,
                };
                let format = arguments
                    .get(1)
                    .and_then(|value| match value {
                        DmValue::String(value) => Some(value.as_str()),
                        _ => None,
                    })
                    .unwrap_or("DDD MMM DD hh:mm:ss YYYY");
                const BYOND_EPOCH_UNIX_SECONDS: i64 = 946_684_800;
                let whole_deciseconds = deciseconds.floor() as i64;
                let seconds =
                    BYOND_EPOCH_UNIX_SECONDS.saturating_add(whole_deciseconds.div_euclid(10));
                let nanos = whole_deciseconds.rem_euclid(10) as u32 * 100_000_000;
                let Some(timestamp) = Utc.timestamp_opt(seconds, nanos).single() else {
                    return Ok(Some(DmValue::Null));
                };
                let mut rendered = format.to_owned();
                for (token, value) in [
                    ("Month", timestamp.format("%B").to_string()),
                    ("YYYY", timestamp.format("%Y").to_string()),
                    ("DDD", timestamp.format("%a").to_string()),
                    ("MMM", timestamp.format("%b").to_string()),
                    ("MM", timestamp.format("%m").to_string()),
                    ("DD", timestamp.format("%d").to_string()),
                    ("hh", timestamp.format("%H").to_string()),
                    ("mm", timestamp.format("%M").to_string()),
                    ("ss", timestamp.format("%S").to_string()),
                ] {
                    rendered = rendered.replace(token, &value);
                }
                return Ok(Some(DmValue::String(rendered)));
            }
            "rgb2num" if arguments.len() <= 2 => {
                let color = match arguments.first() {
                    None | Some(DmValue::Null) => "#FFFFFF",
                    Some(DmValue::String(color)) => color,
                    _ => return Err(EcsVmError::DmRuntime("bad color".into())),
                };
                let (channels, has_alpha) = parse_dm_hex_color(color)
                    .ok_or_else(|| EcsVmError::DmRuntime("bad color".into()))?;
                let space = integer_argument(arguments.get(1), 0);
                let mut values = rgb_colorspace(channels, space).ok_or_else(|| {
                    EcsVmError::DmRuntime(format!("failed to parse colorspace {space}"))
                })?;
                if has_alpha {
                    values.push(f64::from(channels[3]));
                }
                return Ok(Some(DmValue::list(
                    values.into_iter().map(DmValue::Number).collect(),
                )));
            }
            "refcount" if arguments.len() == 1 => {
                return Ok(Some(DmValue::Number(
                    self.reference_count(&arguments[0], active_frames) as f64,
                )));
            }
            "winexists" if arguments.len() == 2 => {
                let control = match &arguments[1] {
                    DmValue::String(value) => value.as_str(),
                    _ => return Ok(Some(DmValue::String(String::new()))),
                };
                self.runtime.ui_event(
                    &mut self.world,
                    crate::DmUiEvent::InterfaceQuery {
                        recipient: arguments[0].clone(),
                        control: control.to_owned(),
                    },
                )?;
                return Ok(Some(DmValue::String(
                    self.interface_exists(&arguments[0], control),
                )));
            }
            "winget" if arguments.len() == 3 => {
                let control = match &arguments[1] {
                    DmValue::Null => "",
                    value => {
                        return Ok(Some(DmValue::String(self.interface_get(
                            &arguments[0],
                            &self.stringify(value),
                            &self.stringify(&arguments[2]),
                        ))));
                    }
                };
                return Ok(Some(DmValue::String(self.interface_get(
                    &arguments[0],
                    control,
                    &self.stringify(&arguments[2]),
                ))));
            }
            "winset" if arguments.len() == 3 => {
                let control = match &arguments[1] {
                    DmValue::Null => String::new(),
                    value => self.stringify(value),
                };
                let parameters = match &arguments[2] {
                    DmValue::String(value) => value.clone(),
                    DmValue::List(list) | DmValue::AssociativeList(list) => {
                        list_to_params(self, list)
                    }
                    value => {
                        return Err(EcsVmError::Native {
                            name,
                            message: format!("invalid params argument {value:?}"),
                        });
                    }
                };
                self.record_winset_control(&arguments[0], &control, &parameters);
                self.runtime.ui_event(
                    &mut self.world,
                    crate::DmUiEvent::Winset {
                        recipient: arguments[0].clone(),
                        control,
                        parameters,
                    },
                )?;
                return Ok(Some(DmValue::Null));
            }
            "winclone" if arguments.len() == 3 => {
                let template = self.stringify(&arguments[1]);
                let clone = self.stringify(&arguments[2]);
                if template.is_empty() || clone.is_empty() {
                    return Ok(Some(DmValue::Number(0.0)));
                }
                self.record_winclone_control(&arguments[0], &template, &clone);
                // DreamDaemon transports winclone through the same two-string
                // command packet as winset: the first string is the template
                // and the second is the new clone id.
                self.runtime.ui_event(
                    &mut self.world,
                    crate::DmUiEvent::Winset {
                        recipient: arguments[0].clone(),
                        control: template,
                        parameters: clone,
                    },
                )?;
                return Ok(Some(DmValue::Number(1.0)));
            }
            "winshow" if arguments.len() == 3 => {
                let visible = arguments[2].truthy();
                let control = self.stringify(&arguments[1]);
                let parameters = format!("is-visible={visible}");
                self.record_winset_control(&arguments[0], &control, &parameters);
                self.runtime.ui_event(
                    &mut self.world,
                    crate::DmUiEvent::Winset {
                        recipient: arguments[0].clone(),
                        control,
                        parameters,
                    },
                )?;
                return Ok(Some(DmValue::Null));
            }
            _ => {}
        }
        if name == "matrix" {
            let ResolvedTypeQuery::Type(type_id) = self
                .runtime
                .resolve_type_query(&TypeQuery::Path("/matrix".into()))
            else {
                return Err(EcsVmError::UnknownType(u32::MAX));
            };
            let matrix = match arguments {
                [] | [DmValue::Null] => NativeMatrix::default(),
                [DmValue::Entity(entity)] => self
                    .world
                    .get::<NativeMatrix>(*entity)
                    .cloned()
                    .ok_or(EcsVmError::InvalidEntity(*entity))?,
                [a, b, c, d, e, f] => {
                    let number = |value: &DmValue| match value {
                        DmValue::Number(value) => Ok(*value),
                        DmValue::Null => Ok(0.0),
                        _ => Err(EcsVmError::ExpectedNumber),
                    };
                    NativeMatrix {
                        values: [
                            number(a)?,
                            number(b)?,
                            number(c)?,
                            number(d)?,
                            number(e)?,
                            number(f)?,
                        ],
                    }
                }
                _ => {
                    return Err(EcsVmError::Native {
                        name,
                        message: format!("unsupported matrix constructor arguments {arguments:?}"),
                    });
                }
            };
            let entity = self.allocate(type_id)?;
            self.world.entity_mut(entity).insert(matrix);
            return Ok(Some(DmValue::Entity(entity)));
        }
        match name.as_str() {
            "block" if arguments.len() == 2 => {
                let turf_position = |value: &DmValue| match value {
                    DmValue::Entity(entity) => self
                        .world
                        .get::<crate::map_loader::MapPosition>(*entity)
                        .copied(),
                    _ => None,
                };
                let (Some(start), Some(end)) =
                    (turf_position(&arguments[0]), turf_position(&arguments[1]))
                else {
                    return Ok(Some(DmValue::list(Vec::new())));
                };
                let mut turfs = Vec::new();
                for z in start.z.min(end.z)..=start.z.max(end.z) {
                    for y in start.y.min(end.y)..=start.y.max(end.y) {
                        for x in start.x.min(end.x)..=start.x.max(end.x) {
                            if let Some(turf) = self.locate_turf(x, y, z) {
                                turfs.push(DmValue::Entity(turf));
                            }
                        }
                    }
                }
                return Ok(Some(DmValue::list(turfs)));
            }
            "CRASH" => {
                // tg-derived projects use this sentinel to request a stack
                // trace from the host without aborting the current proc. The
                // two delimited payload fields contain source metadata.
                if matches!(arguments.first(), Some(DmValue::String(message)) if message.contains("%//%"))
                {
                    let message = arguments.first().cloned().unwrap_or(DmValue::Null);
                    self.runtime.output(
                        &mut self.world,
                        crate::DmOutputTarget::WorldLog,
                        message,
                    )?;
                    return Ok(Some(DmValue::Null));
                }
                return Err(EcsVmError::UncaughtThrow(
                    arguments.first().cloned().unwrap_or(DmValue::Null),
                ));
            }
            "isnull" if arguments.len() == 1 => {
                return Ok(Some(DmValue::Number(
                    matches!(arguments[0], DmValue::Null) as u8 as f64,
                )));
            }
            "isnum" if arguments.len() == 1 => {
                return Ok(Some(DmValue::Number(
                    matches!(arguments[0], DmValue::Number(_)) as u8 as f64,
                )));
            }
            "istext" if arguments.len() == 1 => {
                return Ok(Some(DmValue::Number(
                    matches!(arguments[0], DmValue::String(_)) as u8 as f64,
                )));
            }
            "islist" if arguments.len() == 1 => {
                return Ok(Some(DmValue::Number(matches!(
                    arguments[0],
                    DmValue::List(_) | DmValue::AssociativeList(_)
                ) as u8 as f64)));
            }
            "isicon" if arguments.len() == 1 => {
                let matches = matches!(
                    &arguments[0],
                    DmValue::Entity(entity)
                        if matches!(
                            self.world.get::<NativeStartupObject>(*entity),
                            Some(NativeStartupObject(StartupObject::Icon(_)))
                        ) || matches!(
                            self.runtime.resolve_type_query(&TypeQuery::Path("/icon".into())),
                            ResolvedTypeQuery::Type(icon_type)
                                if self.world.get::<crate::DmIdentity>(*entity).is_some_and(
                                    |identity| self.runtime.is_subtype(identity.type_id, icon_type)
                                )
                        )
                );
                return Ok(Some(DmValue::Number(matches as u8 as f64)));
            }
            "icon_states" if (1..=2).contains(&arguments.len()) => {
                let source = match arguments.first() {
                    Some(DmValue::Entity(entity)) => self
                        .world
                        .get::<NativeStartupObject>(*entity)
                        .and_then(|object| match &object.0 {
                            StartupObject::Icon(icon) => match &icon.source {
                                NativeValue::Resource(id) => self.runtime.resource_path(*id),
                                NativeValue::ResourcePath(path)
                                | NativeValue::Path(path)
                                | NativeValue::Text(path) => Some(path.clone()),
                                _ => None,
                            },
                            _ => None,
                        }),
                    value => native_file_path(self.runtime.as_ref(), value),
                };
                let Some(path) = source
                    .as_deref()
                    .and_then(|path| sandboxed_path(self.runtime.as_ref(), path))
                else {
                    return Ok(Some(DmValue::list(Vec::new())));
                };
                let metadata = match std::fs::metadata(&path) {
                    Ok(metadata) if metadata.len() <= 64 * 1024 * 1024 => metadata,
                    _ => return Ok(Some(DmValue::list(Vec::new()))),
                };
                let _ = metadata;
                let bytes = match std::fs::read(path) {
                    Ok(bytes) => bytes,
                    Err(_) => return Ok(Some(DmValue::list(Vec::new()))),
                };
                let states = match rustydream_resources::runtime::parse_dmi(
                    &bytes,
                    rustydream_resources::runtime::ResourceLimits::default(),
                ) {
                    Ok(metadata) => metadata
                        .states
                        .into_iter()
                        .map(|state| DmValue::String(state.name))
                        .collect(),
                    Err(_) => Vec::new(),
                };
                return Ok(Some(DmValue::list(states)));
            }
            predicate @ ("isarea" | "ismob" | "isobj" | "isturf" | "ismovable" | "isloc")
                if arguments.len() == 1 =>
            {
                let root = match predicate {
                    "isarea" => "/area",
                    "ismob" => "/mob",
                    "isobj" => "/obj",
                    "isturf" => "/turf",
                    "ismovable" => "/atom/movable",
                    "isloc" => "/atom",
                    _ => unreachable!(),
                };
                let matches = match (
                    &arguments[0],
                    self.runtime
                        .resolve_type_query(&TypeQuery::Path(root.into())),
                ) {
                    (DmValue::Entity(entity), ResolvedTypeQuery::Type(expected)) => self
                        .world
                        .get::<crate::DmIdentity>(*entity)
                        .is_some_and(|identity| {
                            self.runtime.is_subtype(identity.type_id, expected)
                        }),
                    _ => false,
                };
                return Ok(Some(DmValue::Number(matches as u8 as f64)));
            }
            "file" if arguments.len() == 1 => {
                return Ok(Some(
                    native_file_path(self.runtime.as_ref(), arguments.first())
                        .map(DmValue::String)
                        .unwrap_or(DmValue::Null),
                ));
            }
            "fcopy_rsc" if arguments.len() == 1 => {
                return Ok(Some(
                    native_file_path(self.runtime.as_ref(), arguments.first())
                        .and_then(|path| {
                            sandboxed_path(self.runtime.as_ref(), &path)
                                .filter(|candidate| candidate.is_file())
                                .map(|_| DmValue::String(path))
                        })
                        .unwrap_or(DmValue::Null),
                ));
            }
            "isfile" if arguments.len() == 1 => {
                let path = native_file_path(self.runtime.as_ref(), arguments.first());
                let exists = path
                    .as_deref()
                    .and_then(|path| sandboxed_path(self.runtime.as_ref(), path))
                    .is_some_and(|path| path.is_file());
                return Ok(Some(DmValue::Number(u8::from(exists) as f64)));
            }
            "md5" | "md5asfile" if arguments.len() == 1 => {
                let bytes = if name == "md5asfile"
                    || matches!(
                        arguments.first(),
                        Some(DmValue::Resource(_) | DmValue::ResourcePath(_))
                    ) {
                    let Some(path) = native_file_path(self.runtime.as_ref(), arguments.first())
                        .as_deref()
                        .and_then(|path| sandboxed_path(self.runtime.as_ref(), path))
                    else {
                        return Ok(Some(DmValue::Null));
                    };
                    let metadata =
                        std::fs::metadata(&path).map_err(|error| EcsVmError::Native {
                            name: name.clone(),
                            message: error.to_string(),
                        })?;
                    if metadata.len() > 64 * 1024 * 1024 {
                        return Err(EcsVmError::Native {
                            name,
                            message: "file exceeds 64 MiB bound".into(),
                        });
                    }
                    std::fs::read(path).map_err(|error| EcsVmError::Native {
                        name: name.clone(),
                        message: error.to_string(),
                    })?
                } else {
                    crate::dm_string(arguments.first().unwrap()).into_bytes()
                };
                return Ok(Some(DmValue::String(format!("{:x}", md5::compute(bytes)))));
            }
            "file2text" if arguments.len() == 1 => {
                let Some(path) = native_file_path(self.runtime.as_ref(), arguments.first())
                    .as_deref()
                    .and_then(|path| sandboxed_path(self.runtime.as_ref(), path))
                else {
                    return Ok(Some(DmValue::Null));
                };
                let metadata = match std::fs::metadata(&path) {
                    Ok(metadata) => metadata,
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                        return Ok(Some(DmValue::Null));
                    }
                    Err(error) => {
                        return Err(EcsVmError::Native {
                            name,
                            message: error.to_string(),
                        });
                    }
                };
                if metadata.len() > 64 * 1024 * 1024 {
                    return Err(EcsVmError::Native {
                        name,
                        message: format!("file exceeds 64 MiB bound: {} bytes", metadata.len()),
                    });
                }
                let text = std::fs::read_to_string(path).map_err(|error| EcsVmError::Native {
                    name,
                    message: error.to_string(),
                })?;
                return Ok(Some(DmValue::String(text)));
            }
            "file2list" if arguments.len() == 1 => {
                let Some(path) = native_file_path(self.runtime.as_ref(), arguments.first())
                    .as_deref()
                    .and_then(|path| sandboxed_path(self.runtime.as_ref(), path))
                else {
                    return Ok(Some(DmValue::Null));
                };
                let metadata = match std::fs::metadata(&path) {
                    Ok(metadata) => metadata,
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                        return Ok(Some(DmValue::Null));
                    }
                    Err(error) => {
                        return Err(EcsVmError::Native {
                            name,
                            message: error.to_string(),
                        });
                    }
                };
                if metadata.len() > 64 * 1024 * 1024 {
                    return Err(EcsVmError::Native {
                        name,
                        message: format!("file exceeds 64 MiB bound: {} bytes", metadata.len()),
                    });
                }
                let text = std::fs::read_to_string(path).map_err(|error| EcsVmError::Native {
                    name,
                    message: error.to_string(),
                })?;
                // Rust's `lines` matches file2list's useful behavior here:
                // CRLF is normalized, interior blank lines are retained, and
                // a final line terminator does not manufacture an extra item.
                return Ok(Some(DmValue::list(
                    text.lines()
                        .map(|line| DmValue::String(line.to_owned()))
                        .collect(),
                )));
            }
            "fexists" if arguments.len() == 1 => {
                let exists = text_argument(arguments.first())
                    .and_then(|path| sandboxed_path_exists(self.runtime.as_ref(), path))
                    .unwrap_or(false);
                return Ok(Some(DmValue::Number(u8::from(exists) as f64)));
            }
            "lowertext" if arguments.len() == 1 => {
                return Ok(Some(
                    text_argument(arguments.first())
                        .map_or(DmValue::Null, |value| DmValue::String(value.to_lowercase())),
                ));
            }
            "uppertext" if arguments.len() == 1 => {
                return Ok(Some(
                    text_argument(arguments.first())
                        .map_or(DmValue::Null, |value| DmValue::String(value.to_uppercase())),
                ));
            }
            "url_encode" if (1..=2).contains(&arguments.len()) => {
                let format = integer_argument(arguments.get(1), 0);
                if format != 0 {
                    return Err(EcsVmError::Native {
                        name,
                        message: format!("only url_encode format 0 is supported, got {format}"),
                    });
                }
                let plain_text = arguments
                    .first()
                    .map(|value| self.stringify(value))
                    .unwrap_or_default();
                return Ok(Some(DmValue::String(form_url_encode(&plain_text))));
            }
            "url_decode" if arguments.len() == 1 => {
                let decoded = text_argument(arguments.first())
                    .map(form_url_decode)
                    .unwrap_or_default();
                return Ok(Some(DmValue::String(decoded)));
            }
            "list2params" if arguments.len() == 1 => {
                let encoded = match arguments.first() {
                    Some(DmValue::List(list) | DmValue::AssociativeList(list)) => {
                        list_to_params(self, list)
                    }
                    _ => String::new(),
                };
                return Ok(Some(DmValue::String(encoded)));
            }
            "params2list" if arguments.len() == 1 => {
                let list = text_argument(arguments.first())
                    .map(params_to_list)
                    .unwrap_or_else(|| DmList::associative(Vec::new()));
                return Ok(Some(DmValue::AssociativeList(list)));
            }
            "splittext" if (1..=2).contains(&arguments.len()) => {
                let Some(text) = text_argument(arguments.first()) else {
                    return Ok(Some(DmValue::Null));
                };
                let separator = arguments
                    .get(1)
                    .and_then(|value| text_argument(Some(value)))
                    .unwrap_or("");
                let parts = if separator.is_empty() {
                    text.chars()
                        .map(|character| DmValue::String(character.to_string()))
                        .collect()
                } else {
                    text.split(separator)
                        .map(|part| DmValue::String(part.to_owned()))
                        .collect()
                };
                return Ok(Some(DmValue::list(parts)));
            }
            "findtext" | "findtext_char" => {
                if let (Some(DmValue::String(input)), Some(DmValue::Entity(regex))) =
                    (arguments.first(), arguments.get(1))
                    && matches!(
                        self.world.get::<NativeStartupObject>(*regex),
                        Some(NativeStartupObject(StartupObject::Regex(_)))
                    )
                {
                    let position = |index: usize| match arguments.get(index) {
                        Some(DmValue::Number(value)) if value.is_finite() && *value >= 1.0 => {
                            Some(*value as usize)
                        }
                        _ => None,
                    };
                    let found = self.regex_find_in_text(*regex, input, position(2), position(3))?;
                    return Ok(Some(DmValue::Number(found.unwrap_or(0) as f64)));
                }
                return Ok(Some(find_text(arguments, false, false)));
            }
            "findtextEx" | "findtextEx_char" => {
                return Ok(Some(find_text(arguments, false, true)));
            }
            "findlasttext" | "findlasttext_char" => {
                return Ok(Some(find_text(arguments, true, false)));
            }
            "findlasttextEx" | "findlasttextEx_char" => {
                return Ok(Some(find_text(arguments, true, true)));
            }
            "replacetext" | "replacetext_char" => {
                return Ok(Some(replace_text(arguments, false)));
            }
            "replacetextEx" | "replacetextEx_char" => {
                return Ok(Some(replace_text(arguments, true)));
            }
            "ckey" | "ckeyEx" if arguments.len() == 1 => {
                let Some(text) = text_argument(arguments.first()) else {
                    return Ok(Some(DmValue::Null));
                };
                let mut key: String = text
                    .chars()
                    .filter(|character| character.is_ascii_alphanumeric())
                    .collect();
                if name == "ckey" {
                    key.make_ascii_lowercase();
                }
                return Ok(Some(if key.is_empty() {
                    DmValue::Null
                } else {
                    DmValue::String(key)
                }));
            }
            "text2path" if arguments.len() == 1 => {
                let Some(path) = text_argument(arguments.first()) else {
                    return Ok(Some(DmValue::Null));
                };
                let value = match self
                    .runtime
                    .resolve_type_query(&TypeQuery::Path(path.into()))
                {
                    ResolvedTypeQuery::Type(type_id) => DmValue::Type(type_id),
                    ResolvedTypeQuery::Procs(procedures) => procedures
                        .last()
                        .copied()
                        .map(DmValue::Procedure)
                        .unwrap_or(DmValue::Null),
                    ResolvedTypeQuery::Ignored => DmValue::Null,
                };
                return Ok(Some(value));
            }
            "text2ascii" | "text2ascii_char" if (1..=2).contains(&arguments.len()) => {
                return Ok(Some(text_to_ascii(arguments, name == "text2ascii_char")));
            }
            "ascii2text" if arguments.len() == 1 => {
                let text = match arguments.first() {
                    Some(DmValue::Number(value))
                        if value.is_finite()
                            && *value >= 0.0
                            && *value <= char::MAX as u32 as f64 =>
                    {
                        char::from_u32(*value as u32)
                            .map(|character| DmValue::String(character.to_string()))
                            .unwrap_or(DmValue::Null)
                    }
                    _ => DmValue::Null,
                };
                return Ok(Some(text));
            }
            "json_encode" if (1..=2).contains(&arguments.len()) => {
                let value = dm_to_json(arguments.first().unwrap(), 0).map_err(|message| {
                    EcsVmError::Native {
                        name: name.clone(),
                        message,
                    }
                })?;
                let encoded = if arguments.get(1).is_some_and(DmValue::truthy) {
                    serde_json::to_string_pretty(&value)
                } else {
                    serde_json::to_string(&value)
                }
                .map_err(|error| EcsVmError::Native {
                    name,
                    message: error.to_string(),
                })?;
                return Ok(Some(DmValue::String(encoded)));
            }
            "json_decode" if arguments.len() == 1 => {
                let Some(DmValue::String(encoded)) = arguments.first() else {
                    return Err(EcsVmError::Native {
                        name,
                        message: "JSON input must be text".into(),
                    });
                };
                if encoded.len() > 64 * 1024 * 1024 {
                    return Err(EcsVmError::Native {
                        name,
                        message: "JSON input exceeds 64 MiB".into(),
                    });
                }
                let decoded: serde_json::Value =
                    serde_json::from_str(encoded).map_err(|error| EcsVmError::Native {
                        name: name.clone(),
                        message: error.to_string(),
                    })?;
                return json_to_dm(decoded, 0)
                    .map(Some)
                    .map_err(|message| EcsVmError::Native { name, message });
            }
            _ => {}
        }
        if !matches!(
            name.as_str(),
            "rand"
                | "round"
                | "max"
                | "min"
                | "clamp"
                | "isnum"
                | "text2num"
                | "num2text"
                | "copytext"
                | "typesof"
                | "subtypesof"
                | "typecacheof"
                | "image"
                | "icon"
                | "regex"
                | "ispath"
        ) {
            return Ok(None);
        }
        let mut conversion = NativeConversion::default();
        let mut native_arguments = arguments
            .iter()
            .map(|value| dm_to_native(&self.world, value, &mut conversion))
            .collect::<Result<Vec<_>, _>>()?;
        // BYOND's image() constructor accepts `image("state", ...)` as an
        // icon-state-only appearance using the default image icon. Keyed calls
        // have already been expanded to formal slots, so move that shorthand
        // from `icon` to `icon_state` without disturbing named layer/dir args.
        if name == "image" && matches!(native_arguments.first(), Some(core::NativeValue::Text(_))) {
            let state = std::mem::replace(&mut native_arguments[0], core::NativeValue::Null);
            if native_arguments.len() < 3 {
                native_arguments.resize(3, core::NativeValue::Null);
            }
            native_arguments[2] = state;
        // BYOND also treats a textual second positional argument as
        // icon_state and leaves loc null.
        } else if name == "image"
            && matches!(native_arguments.get(1), Some(core::NativeValue::Text(_)))
        {
            if native_arguments.len() == 7
                && !matches!(native_arguments.last(), Some(core::NativeValue::Null))
            {
                return Err(EcsVmError::Native {
                    name,
                    message: "ambiguous seven-argument image() shorthand would discard a non-null pixel_y"
                        .into(),
                });
            }
            native_arguments.insert(1, core::NativeValue::Null);
            // Argument materialization has already expanded omitted formals
            // to the declared seven slots. Preserve that arity after shifting
            // the icon_state shorthand into its formal position.
            native_arguments.truncate(7);
        }
        let mut host = EcsNativeHost {
            runtime: self.runtime.as_ref(),
            random_state: &mut self.random_state,
            world: &mut self.world,
            object_error: None,
        };
        let result = match name.as_str() {
            "rand" => core::rand(&mut host, &native_arguments),
            "round" => core::round(&native_arguments),
            "max" => core::max(&native_arguments),
            "min" => core::min(&native_arguments),
            "clamp" if native_arguments.len() == 3 => core::clamp(
                &native_arguments[0],
                &native_arguments[1],
                &native_arguments[2],
            ),
            "isnum" if native_arguments.len() == 1 => Ok(core::isnum(&native_arguments[0])),
            "text2num" if (1..=2).contains(&native_arguments.len()) => {
                core::text2num(&native_arguments[0], native_arguments.get(1))
            }
            "num2text" if (1..=3).contains(&native_arguments.len()) => core::num2text(
                &native_arguments[0],
                native_arguments.get(1),
                native_arguments.get(2),
            ),
            "copytext" if (1..=3).contains(&native_arguments.len()) => core::copytext(
                &native_arguments[0],
                native_arguments.get(1),
                native_arguments.get(2),
            ),
            "image" => core::image(&mut host, &native_arguments),
            "icon" => core::icon(&mut host, &native_arguments),
            "regex" => core::regex(&mut host, &native_arguments),
            "ispath" => core::ispath(&host, &native_arguments),
            "typesof" => Ok(core::typesof(
                &host,
                &native_arguments
                    .iter()
                    .filter_map(query)
                    .collect::<Vec<_>>(),
            )),
            "subtypesof" if arguments.len() == 1 => Ok(core::subtypesof(
                &host,
                &query(&native_arguments[0]).unwrap_or(TypeQuery::Path(String::new())),
            )),
            "typecacheof" if !arguments.is_empty() => Ok(core::typecacheof(
                &host,
                &native_arguments
                    .iter()
                    .filter_map(query)
                    .collect::<Vec<_>>(),
                false,
            )),
            _ => {
                return Err(EcsVmError::Native {
                    name,
                    message: format!("invalid argument count {}", arguments.len()),
                });
            }
        }
        .map_err(|error| EcsVmError::Native {
            name,
            message: format!("{}; arguments={native_arguments:?}", error),
        })?;
        if let Some(error) = host.object_error {
            return Err(error);
        }
        drop(host);
        native_to_dm(&self.world, result, &conversion).map(Some)
    }
}

fn list_to_params(vm: &EcsVm, list: &DmList) -> String {
    let associations = list.association_entries();
    list.values()
        .into_iter()
        .map(|entry| {
            let key = form_url_encode(&vm.stringify(&entry));
            associations
                .iter()
                .find(|(candidate, _)| candidate == &entry)
                .map_or(key.clone(), |(_, value)| {
                    format!("{key}={}", form_url_encode(&vm.stringify(value)))
                })
        })
        .collect::<Vec<_>>()
        .join("&")
}

fn form_url_encode(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(char::from(byte));
            }
            b' ' => encoded.push('+'),
            _ => {
                use std::fmt::Write as _;
                let _ = write!(encoded, "%{byte:02X}");
            }
        }
    }
    encoded
}

fn form_url_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => decoded.push(b' '),
            b'%' if index + 2 < bytes.len() => {
                let hex = |byte: u8| match byte {
                    b'0'..=b'9' => Some(byte - b'0'),
                    b'a'..=b'f' => Some(byte - b'a' + 10),
                    b'A'..=b'F' => Some(byte - b'A' + 10),
                    _ => None,
                };
                if let (Some(high), Some(low)) = (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                    decoded.push((high << 4) | low);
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

fn params_to_list(params: &str) -> DmList {
    let mut grouped: Vec<(String, Vec<String>)> = Vec::new();
    for parameter in params.split(['&', ';']).filter(|part| !part.is_empty()) {
        let (raw_key, raw_value) = parameter.split_once('=').unwrap_or((parameter, ""));
        let key = form_url_decode(raw_key);
        let value = form_url_decode(raw_value);
        if let Some((_, values)) = grouped.iter_mut().find(|(candidate, _)| candidate == &key) {
            values.push(value);
        } else {
            grouped.push((key, vec![value]));
        }
    }
    DmList::associative(
        grouped
            .into_iter()
            .map(|(key, mut values)| {
                let value = if values.len() == 1 {
                    DmValue::String(values.pop().expect("one parameter value"))
                } else {
                    DmValue::list(values.into_iter().map(DmValue::String).collect())
                };
                (DmValue::String(key), value)
            })
            .collect(),
    )
}

fn dm_to_json(value: &DmValue, depth: usize) -> Result<serde_json::Value, String> {
    if depth > 64 {
        return Err("DM value exceeds JSON nesting limit".into());
    }
    Ok(match value {
        DmValue::Null => serde_json::Value::Null,
        DmValue::Number(value) => serde_json::Number::from_f64(*value)
            .map(serde_json::Value::Number)
            .unwrap_or(serde_json::Value::Null),
        DmValue::String(value) | DmValue::TypePath(value) | DmValue::ResourcePath(value) => {
            serde_json::Value::String(value.clone())
        }
        DmValue::List(list) | DmValue::AssociativeList(list) => {
            let associations = list.association_entries();
            if associations.is_empty() {
                serde_json::Value::Array(
                    list.values()
                        .iter()
                        .map(|value| dm_to_json(value, depth + 1))
                        .collect::<Result<_, _>>()?,
                )
            } else {
                let mut object = serde_json::Map::new();
                for (key, value) in associations {
                    object.insert(crate::dm_string(&key), dm_to_json(&value, depth + 1)?);
                }
                serde_json::Value::Object(object)
            }
        }
        DmValue::Type(type_id) => serde_json::Value::String(format!("type#{type_id}")),
        DmValue::Tuple(values) => serde_json::Value::Array(
            values
                .iter()
                .map(|value| dm_to_json(value, depth + 1))
                .collect::<Result<_, _>>()?,
        ),
        DmValue::Entity(_)
        | DmValue::Resource(_)
        | DmValue::Procedure(_)
        | DmValue::OutputTarget(_)
        | DmValue::Raw(_) => serde_json::Value::Null,
    })
}

fn json_to_dm(value: serde_json::Value, depth: usize) -> Result<DmValue, String> {
    if depth > 64 {
        return Err("JSON value exceeds DM nesting limit".into());
    }
    Ok(match value {
        serde_json::Value::Null => DmValue::Null,
        serde_json::Value::Bool(value) => DmValue::Number(value as u8 as f64),
        serde_json::Value::Number(value) => DmValue::Number(
            value
                .as_f64()
                .ok_or_else(|| "JSON number is outside DM numeric range".to_owned())?,
        ),
        serde_json::Value::String(value) => DmValue::String(value),
        serde_json::Value::Array(values) => DmValue::list(
            values
                .into_iter()
                .map(|value| json_to_dm(value, depth + 1))
                .collect::<Result<_, _>>()?,
        ),
        serde_json::Value::Object(values) => DmValue::associative_list(
            values
                .into_iter()
                .map(|(key, value)| Ok((DmValue::String(key), json_to_dm(value, depth + 1)?)))
                .collect::<Result<_, String>>()?,
        ),
    })
}

fn sandboxed_path_exists(runtime: &dyn GeneratedRuntime, path: &str) -> Option<bool> {
    sandboxed_path(runtime, path).map(|path| path.exists())
}

fn sandboxed_path(runtime: &dyn GeneratedRuntime, path: &str) -> Option<std::path::PathBuf> {
    let relative = Path::new(path);
    if relative.is_absolute()
        || relative.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return None;
    }
    runtime.sandbox_root().map(|root| root.join(relative))
}

fn native_file_path(runtime: &dyn GeneratedRuntime, value: Option<&DmValue>) -> Option<String> {
    match value? {
        DmValue::String(path) | DmValue::TypePath(path) | DmValue::ResourcePath(path) => {
            Some(path.clone())
        }
        DmValue::Resource(id) => runtime.resource_path(*id),
        _ => None,
    }
}

fn text_to_ascii(arguments: &[DmValue], by_character: bool) -> DmValue {
    let Some(text) = text_argument(arguments.first()) else {
        return DmValue::Number(0.0);
    };
    let mut position = arguments
        .get(1)
        .and_then(|value| match value {
            DmValue::Number(value) => Some(*value as isize),
            _ => None,
        })
        .unwrap_or(1);
    let units: Vec<u32> = if by_character {
        text.chars().map(u32::from).collect()
    } else {
        text.encode_utf16().map(u32::from).collect()
    };
    if position == 0 {
        position = 1;
    } else if position < 0 {
        position += units.len() as isize + 1;
    }
    if position < 1 || position as usize > units.len() {
        DmValue::Number(0.0)
    } else {
        DmValue::Number(units[position as usize - 1] as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacetext_coerces_numeric_zero_replacement_to_text() {
        let arguments = [
            DmValue::String("value=[marker]".into()),
            DmValue::String("[marker]".into()),
            DmValue::Number(0.0),
        ];
        assert_eq!(
            replace_text(&arguments, true),
            DmValue::String("value=0".into())
        );
    }
}
