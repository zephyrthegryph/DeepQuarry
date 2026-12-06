use crate::{DmValue, EcsVmError, GeneratedRuntime, MetadataRuntime};
use bevy_ecs::prelude::*;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct AuxmosGas {
    pub id: String,
    pub name: String,
    pub specific_heat: f64,
    pub fusion_power: f64,
    pub moles_visible: f64,
}

#[derive(Resource, Clone, Debug, Default)]
pub struct AuxmosState {
    pub initialized: bool,
    pub world_dimensions: Option<(u32, u32, u32)>,
    pub gases: BTreeMap<String, AuxmosGas>,
    pub mixtures: BTreeMap<Entity, AuxmosMixture>,
    next_mixture: u64,
    watched_mixtures: BTreeMap<u64, u8>,
    dirty_mixtures: BTreeMap<u64, u8>,
    mixture_revisions: BTreeMap<u64, u64>,
    atmosphere_turfs: BTreeMap<Entity, AtmosphereTurf>,
    pipe_topology: PipeTopology,
}

#[derive(Clone, Debug, Default)]
struct AtmosphereTurf {
    mixture: Option<u64>,
    flags: i32,
    blocked: bool,
    adjacency: BTreeMap<Entity, u8>,
}

#[derive(Clone, Debug, Default)]
struct PipeTopology {
    ports: BTreeMap<u32, PipePort>,
    edges: BTreeSet<(u32, u32)>,
    regions: BTreeMap<u32, PipeRegion>,
    next_region: u32,
}

#[derive(Clone, Copy, Debug)]
struct PipePort {
    mixture: u64,
    volume: f64,
    region: u32,
}

#[derive(Clone, Debug)]
struct PipeRegion {
    ports: Vec<u32>,
    mixture: u64,
    volume: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AuxmosMixture {
    pub handle: u64,
    pub volume: f64,
    pub temperature: f64,
    pub moles: BTreeMap<String, f64>,
}

fn field(
    runtime: &dyn GeneratedRuntime,
    world: &World,
    entity: Entity,
    name: &str,
) -> Result<DmValue, EcsVmError> {
    runtime.load_field(world, entity, name)
}

fn text(value: DmValue, name: &str) -> Result<String, EcsVmError> {
    match value {
        DmValue::String(value) | DmValue::TypePath(value) => Ok(value),
        value => Err(EcsVmError::Unsupported(format!(
            "Auxmos gas field {name} expected text, received {value:?}"
        ))),
    }
}

fn number(value: DmValue, name: &str) -> Result<f64, EcsVmError> {
    match value {
        DmValue::Number(value) if value.is_finite() => Ok(value),
        DmValue::Null => Ok(0.0),
        value => Err(EcsVmError::Unsupported(format!(
            "Auxmos gas field {name} expected number, received {value:?}"
        ))),
    }
}

fn gas_from_entity(
    runtime: &dyn GeneratedRuntime,
    world: &World,
    entity: Entity,
) -> Result<AuxmosGas, EcsVmError> {
    Ok(AuxmosGas {
        id: text(field(runtime, world, entity, "id")?, "id")?,
        name: text(field(runtime, world, entity, "name")?, "name")?,
        specific_heat: number(
            field(runtime, world, entity, "specific_heat")?,
            "specific_heat",
        )?,
        fusion_power: number(
            field(runtime, world, entity, "fusion_power")?,
            "fusion_power",
        )?,
        moles_visible: number(
            field(runtime, world, entity, "moles_visible")?,
            "moles_visible",
        )?,
    })
}

fn register_gas(
    runtime: &dyn GeneratedRuntime,
    world: &mut World,
    value: &DmValue,
) -> Result<(), EcsVmError> {
    let DmValue::Entity(entity) = value else {
        return Err(EcsVmError::ExpectedEntity);
    };
    let gas = gas_from_entity(runtime, world, *entity)?;
    world
        .get_resource_or_insert_with(AuxmosState::default)
        .gases
        .insert(gas.id.clone(), gas);
    Ok(())
}

const MAX_RUST_G_FILE_BYTES: u64 = 64 * 1024 * 1024;

fn sandbox_path(runtime: &dyn GeneratedRuntime, value: &DmValue) -> Result<PathBuf, EcsVmError> {
    let (DmValue::String(relative) | DmValue::TypePath(relative)) = value else {
        return Err(EcsVmError::Unsupported(format!(
            "rust_g file path must be text, received {value:?}"
        )));
    };
    let relative = Path::new(relative);
    if relative.is_absolute()
        || relative.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err(EcsVmError::Unsupported(
            "rust_g file path escapes the project sandbox".into(),
        ));
    }
    let root = runtime.sandbox_root().ok_or_else(|| {
        EcsVmError::Unsupported("rust_g project sandbox is not configured".into())
    })?;
    Ok(root.join(relative))
}

fn ensure_existing_sandbox_path(
    runtime: &dyn GeneratedRuntime,
    path: PathBuf,
) -> Result<PathBuf, EcsVmError> {
    let root = runtime
        .sandbox_root()
        .and_then(|root| root.canonicalize().ok())
        .ok_or_else(|| EcsVmError::Unsupported("rust_g project sandbox is unavailable".into()))?;
    let canonical = path.canonicalize().map_err(|error| {
        EcsVmError::Unsupported(format!("rust_g path {} failed: {error}", path.display()))
    })?;
    if !canonical.starts_with(root) {
        return Err(EcsVmError::Unsupported(
            "rust_g path resolves outside the project sandbox".into(),
        ));
    }
    Ok(canonical)
}

fn ensure_sandbox_write_parent(
    runtime: &dyn GeneratedRuntime,
    path: &Path,
) -> Result<(), EcsVmError> {
    let parent = path.parent().ok_or_else(|| {
        EcsVmError::Unsupported("rust_g file_write path has no parent directory".into())
    })?;
    let mut existing = parent;
    while !existing.exists() {
        existing = existing.parent().ok_or_else(|| {
            EcsVmError::Unsupported("rust_g file_write has no existing sandbox ancestor".into())
        })?;
    }
    ensure_existing_sandbox_path(runtime, existing.to_owned())?;
    std::fs::create_dir_all(parent).map_err(|error| {
        EcsVmError::Unsupported(format!(
            "rust_g could not create {}: {error}",
            parent.display()
        ))
    })?;
    ensure_existing_sandbox_path(runtime, parent.to_owned())?;
    Ok(())
}

fn pipe_number(field: &str, record: usize) -> Result<f64, EcsVmError> {
    field.parse::<f64>().map_err(|error| {
        EcsVmError::Unsupported(format!(
            "invalid pipenet number {field:?} at record {record}: {error}"
        ))
    })
}

fn topology_pipe_number(
    field: &str,
    record: usize,
    field_index: usize,
    encoded_record: &str,
) -> Result<f64, EcsVmError> {
    field.parse::<f64>().map_err(|error| {
        EcsVmError::Unsupported(format!(
            "invalid pipenet number {field:?} in field {field_index} at record {record} ({encoded_record:?}): {error}"
        ))
    })
}

fn apply_pipe_topology_batch(world: &mut World, encoded: &str) -> Result<DmValue, EcsVmError> {
    let mut state = world.get_resource_or_insert_with(AuxmosState::default);
    let topology = &mut state.pipe_topology;
    for (record_index, record) in encoded.split_terminator(';').enumerate() {
        let fields: Vec<_> = record.split(',').collect();
        if fields.len() != 4 {
            return Err(EcsVmError::Unsupported(format!(
                "pipenet operation {record_index} must contain four fields"
            )));
        }
        let parse = |field_index: usize| {
            topology_pipe_number(fields[field_index], record_index, field_index, record)
        };
        let opcode = parse(0)? as u8;
        let first = parse(1)? as u32;
        let second = parse(2)?;
        let volume = parse(3)?;
        match opcode {
            1 => {
                let previous = topology.ports.get(&first).map_or(0, |port| port.region);
                topology.ports.insert(
                    first,
                    PipePort {
                        mixture: second as u64,
                        volume: volume.max(0.0),
                        region: previous,
                    },
                );
            }
            2 | 7 => {
                topology.ports.remove(&first);
                topology.edges.retain(|&(a, b)| a != first && b != first);
            }
            3 | 4 => {
                let second = second as u32;
                let edge = if first < second {
                    (first, second)
                } else {
                    (second, first)
                };
                if opcode == 3 {
                    if !topology.ports.contains_key(&first) || !topology.ports.contains_key(&second)
                    {
                        return Err(EcsVmError::Unsupported(format!(
                            "invalid pipenet connection {first}<->{second}"
                        )));
                    }
                    if first != second {
                        topology.edges.insert(edge);
                    }
                } else {
                    topology.edges.remove(&edge);
                }
            }
            5 => *topology = PipeTopology::default(),
            6 => {
                let Some(region) = topology.regions.get_mut(&first) else {
                    return Err(EcsVmError::Unsupported(format!(
                        "cannot bind missing pipenet region {first}"
                    )));
                };
                region.mixture = second as u64;
            }
            _ => {
                return Err(EcsVmError::Unsupported(format!(
                    "unknown pipenet opcode {opcode} at record {record_index}"
                )));
            }
        }
    }

    let old_regions = std::mem::take(&mut topology.regions);
    let mut adjacency = BTreeMap::<u32, Vec<u32>>::new();
    for &id in topology.ports.keys() {
        adjacency.entry(id).or_default();
    }
    for &(first, second) in &topology.edges {
        adjacency.entry(first).or_default().push(second);
        adjacency.entry(second).or_default().push(first);
    }
    let mut visited = BTreeSet::new();
    let mut output = Vec::new();
    let roots: Vec<_> = topology.ports.keys().copied().collect();
    let mut used_regions = BTreeSet::new();
    for root in roots {
        if !visited.insert(root) {
            continue;
        }
        let mut queue = VecDeque::from([root]);
        let mut ports = Vec::new();
        while let Some(port) = queue.pop_front() {
            ports.push(port);
            for &neighbor in adjacency.get(&port).into_iter().flatten() {
                if visited.insert(neighbor) {
                    queue.push_back(neighbor);
                }
            }
        }
        ports.sort_unstable();
        let mut prior = BTreeMap::<u32, f64>::new();
        let mut sources = BTreeMap::<u64, f64>::new();
        let mut total_volume = 0.0;
        for port_id in &ports {
            let port = topology.ports[port_id];
            total_volume += port.volume;
            if port.region == 0 {
                *sources.entry(port.mixture).or_default() += 1.0;
            } else {
                *prior.entry(port.region).or_default() += port.volume;
            }
        }
        let region = prior
            .keys()
            .copied()
            .find(|region| used_regions.insert(*region))
            .unwrap_or_else(|| {
                topology.next_region = topology.next_region.wrapping_add(1).max(1);
                used_regions.insert(topology.next_region);
                topology.next_region
            });
        for (&prior_id, &contribution) in &prior {
            if let Some(previous) = old_regions.get(&prior_id)
                && previous.mixture != 0
                && previous.volume > 0.0
            {
                *sources.entry(previous.mixture).or_default() +=
                    (contribution / previous.volume).clamp(0.0, 1.0);
            }
        }
        for port_id in &ports {
            topology.ports.get_mut(port_id).unwrap().region = region;
        }
        output.extend([
            DmValue::Number(region as f64),
            DmValue::Number(ports.len() as f64),
            DmValue::Number(prior.len() as f64),
            DmValue::Number(sources.len() as f64),
            DmValue::Number(total_volume),
        ]);
        output.extend(ports.iter().map(|id| DmValue::Number(*id as f64)));
        for (&id, &volume) in &prior {
            output.extend([DmValue::Number(id as f64), DmValue::Number(volume)]);
        }
        for (&mixture, &ratio) in &sources {
            output.extend([DmValue::Number(mixture as f64), DmValue::Number(ratio)]);
        }
        topology.regions.insert(
            region,
            PipeRegion {
                ports,
                mixture: 0,
                volume: total_volume,
            },
        );
    }
    Ok(DmValue::list(output))
}

fn publish_pipe_regions(world: &mut World, encoded: &str) -> Result<DmValue, EcsVmError> {
    let mut state = world.get_resource_or_insert_with(AuxmosState::default);
    for (record_index, record) in encoded.split_terminator(';').enumerate() {
        let fields: Vec<_> = record.split(',').collect();
        if fields.len() < 4 {
            return Err(EcsVmError::Unsupported(format!(
                "truncated pipenet publication {record_index}"
            )));
        }
        let region = pipe_number(fields[0], record_index)? as u32;
        let target = pipe_number(fields[1], record_index)? as u64;
        let volume = pipe_number(fields[2], record_index)?;
        let source_count = pipe_number(fields[3], record_index)? as usize;
        if fields.len() != 4 + source_count * 2 {
            return Err(EcsVmError::Unsupported(format!(
                "pipenet publication {record_index} has wrong source count"
            )));
        }
        let snapshots: Vec<_> = (0..source_count)
            .filter_map(|index| {
                let offset = 4 + index * 2;
                let handle = pipe_number(fields[offset], record_index).ok()? as u64;
                let ratio = pipe_number(fields[offset + 1], record_index).ok()?;
                state
                    .mixtures
                    .values()
                    .find(|mixture| mixture.handle == handle)
                    .cloned()
                    .map(|mixture| (mixture, ratio))
            })
            .collect();
        if let Some(target_mixture) = state
            .mixtures
            .values_mut()
            .find(|mixture| mixture.handle == target)
        {
            target_mixture.volume = volume.max(1.0);
            target_mixture.moles.clear();
            let mut temperature_weight = 0.0;
            let mut temperature_total = 0.0;
            for (source, ratio) in snapshots {
                for (gas, moles) in source.moles {
                    *target_mixture.moles.entry(gas).or_default() += moles * ratio;
                }
                temperature_total += source.temperature * ratio;
                temperature_weight += ratio;
            }
            if temperature_weight > 0.0 {
                target_mixture.temperature = temperature_total / temperature_weight;
            }
        }
        if region != 0 {
            let Some(pipe_region) = state.pipe_topology.regions.get_mut(&region) else {
                return Err(EcsVmError::Unsupported(format!(
                    "cannot publish missing pipenet region {region}"
                )));
            };
            pipe_region.mixture = target;
            let ports = pipe_region.ports.clone();
            for port in ports {
                if let Some(entry) = state.pipe_topology.ports.get_mut(&port) {
                    entry.mixture = target;
                }
            }
        }
    }
    Ok(DmValue::Number(1.0))
}

fn gas_mixture_handle(value: &DmValue, name: &str) -> Result<u64, EcsVmError> {
    match value {
        DmValue::Number(value)
            if value.is_finite()
                && *value >= 0.0
                && value.fract() == 0.0
                && *value <= u64::MAX as f64 =>
        {
            Ok(*value as u64)
        }
        value => Err(EcsVmError::Unsupported(format!(
            "{name} expected a gas-mixture arena id, received {value:?}"
        ))),
    }
}

fn gas_mixture_entity(value: &DmValue, name: &str) -> Result<Entity, EcsVmError> {
    match value {
        DmValue::Entity(entity) => Ok(*entity),
        _ => Err(EcsVmError::Unsupported(format!(
            "{name} expected a gas-mixture datum, received {value:?}"
        ))),
    }
}

fn copy_gas_mixture_state(
    world: &mut World,
    destination: Entity,
    source: Entity,
) -> Result<(), EcsVmError> {
    let mut state = world.get_resource_mut::<AuxmosState>().ok_or_else(|| {
        EcsVmError::Unsupported("copy_from used before Auxmos initialization".into())
    })?;
    let copied = state
        .mixtures
        .get(&source)
        .cloned()
        .ok_or_else(|| EcsVmError::Unsupported("copy_from source is not registered".into()))?;
    let destination_mix = state
        .mixtures
        .get_mut(&destination)
        .ok_or_else(|| EcsVmError::Unsupported("copy_from destination is not registered".into()))?;
    destination_mix.volume = copied.volume;
    destination_mix.temperature = copied.temperature;
    destination_mix.moles = copied.moles;
    let handle = destination_mix.handle;
    mark_mixture_changed(&mut state, handle, 0xff);
    Ok(())
}

fn gas_id(value: &DmValue, name: &str) -> Result<String, EcsVmError> {
    match value {
        DmValue::String(value) | DmValue::TypePath(value) => Ok(value.clone()),
        value => Err(EcsVmError::Unsupported(format!(
            "{name} expected a gas id, received {value:?}"
        ))),
    }
}

fn mark_mixture_changed(state: &mut AuxmosState, handle: u64, mask: u8) {
    *state.mixture_revisions.entry(handle).or_default() += 1;
    if let Some(interest) = state.watched_mixtures.get(&handle).copied() {
        state
            .dirty_mixtures
            .entry(handle)
            .and_modify(|dirty| *dirty |= mask & interest)
            .or_insert(mask & interest);
    }
}

fn register_atmosphere_turf(
    runtime: &dyn GeneratedRuntime,
    world: &mut World,
    turf: Entity,
    flags: i32,
) -> Result<(), EcsVmError> {
    if flags < 0 {
        world
            .get_resource_or_insert_with(AuxmosState::default)
            .atmosphere_turfs
            .remove(&turf);
        return Ok(());
    }
    let blocked = runtime
        .load_field(world, turf, "blocks_air")
        .map(|value| value.truthy())
        .unwrap_or(false);
    let mixture = if blocked {
        None
    } else {
        match runtime.load_field(world, turf, "air")? {
            DmValue::Entity(air) => world
                .get_resource::<AuxmosState>()
                .and_then(|state| state.mixtures.get(&air).map(|mixture| mixture.handle)),
            DmValue::Null => None,
            _ => None,
        }
    };
    world
        .get_resource_or_insert_with(AuxmosState::default)
        .atmosphere_turfs
        .insert(
            turf,
            AtmosphereTurf {
                mixture,
                flags,
                blocked,
                adjacency: BTreeMap::new(),
            },
        );
    Ok(())
}

fn update_atmosphere_adjacency(
    runtime: &dyn GeneratedRuntime,
    world: &mut World,
    turf: Entity,
) -> Result<(), EcsVmError> {
    let adjacency = atmosphere_adjacency(runtime, world, turf);
    if let Some(node) = world
        .get_resource_or_insert_with(AuxmosState::default)
        .atmosphere_turfs
        .get_mut(&turf)
    {
        node.adjacency = adjacency;
    }
    Ok(())
}

fn atmosphere_adjacency(
    runtime: &dyn GeneratedRuntime,
    world: &World,
    turf: Entity,
) -> BTreeMap<Entity, u8> {
    let value = runtime
        .load_field(world, turf, "atmos_adjacent_turfs")
        .unwrap_or(DmValue::Null);
    match value {
        DmValue::List(list) | DmValue::AssociativeList(list) => list
            .values()
            .into_iter()
            .filter_map(|value| {
                let DmValue::Entity(neighbor) = value else {
                    return None;
                };
                let direction = match list.get(&DmValue::Entity(neighbor)) {
                    DmValue::Number(value) if value.is_finite() => value as u8,
                    _ => 0,
                };
                Some((neighbor, direction))
            })
            .collect(),
        _ => BTreeMap::new(),
    }
}

fn drain_dirty_gas_mixtures(world: &mut World, observations: bool) -> DmValue {
    let mut state = world.get_resource_or_insert_with(AuxmosState::default);
    let dirty = std::mem::take(&mut state.dirty_mixtures);
    let mut output = Vec::with_capacity(dirty.len() * if observations { 13 } else { 2 });
    for (handle, mask) in dirty {
        output.extend([DmValue::Number(handle as f64), DmValue::Number(mask as f64)]);
        if !observations {
            continue;
        }
        let revision = state.mixture_revisions.get(&handle).copied().unwrap_or(0);
        let mixture = state
            .mixtures
            .values()
            .find(|mixture| mixture.handle == handle);
        let (pressure, temperature, volume, gases, total_moles) = mixture.map_or_else(
            || (0.0, 0.0, 0.0, [0.0; 6], 0.0),
            |mixture| {
                let total_moles = mixture.moles.values().sum::<f64>();
                let pressure = if mixture.volume > 0.0 {
                    total_moles * 8.314_462_618_153_24 * mixture.temperature / mixture.volume
                } else {
                    0.0
                };
                let amount = |id: &str| mixture.moles.get(id).copied().unwrap_or(0.0);
                (
                    pressure,
                    mixture.temperature,
                    mixture.volume,
                    [
                        amount("/datum/gas/oxygen"),
                        amount("/datum/gas/carbon_dioxide"),
                        amount("/datum/gas/plasma"),
                        amount("/datum/gas/methane"),
                        amount("/datum/gas/nitrous_oxide"),
                        amount("/datum/gas/volatile_fuel"),
                    ],
                    total_moles,
                )
            },
        );
        output.extend([
            DmValue::Number(revision as f64),
            DmValue::Number(pressure),
            DmValue::Number(temperature),
            DmValue::Number(volume),
        ]);
        output.extend(gases.into_iter().map(DmValue::Number));
        output.push(DmValue::Number(total_moles));
    }
    DmValue::list(output)
}

/// Install the typed startup subset of Auxmos's Verdigris ABI. These handlers
/// consume ordinary DM objects and lists but persist their native state as a
/// Bevy resource, allowing later atmosphere systems to build on the same ABI.
pub fn install_auxmos_startup_natives(
    runtime: MetadataRuntime,
) -> Result<MetadataRuntime, EcsVmError> {
    runtime
        .with_bevy_external_native("rust_g64", "file_exists", 1, 1, |runtime, _, arguments| {
            let path = sandbox_path(runtime, &arguments[0])?;
            let exists = path.is_file() && ensure_existing_sandbox_path(runtime, path).is_ok();
            Ok(DmValue::String(exists.to_string()))
        })?
        .with_bevy_external_native("rust_g64", "file_read", 1, 1, |runtime, _, arguments| {
            let path =
                ensure_existing_sandbox_path(runtime, sandbox_path(runtime, &arguments[0])?)?;
            let metadata = std::fs::metadata(&path).map_err(|error| {
                EcsVmError::Unsupported(format!(
                    "rust_g file_read {} failed: {error}",
                    path.display()
                ))
            })?;
            if metadata.len() > MAX_RUST_G_FILE_BYTES {
                return Err(EcsVmError::Unsupported(format!(
                    "rust_g file_read exceeds {MAX_RUST_G_FILE_BYTES} byte limit"
                )));
            }
            std::fs::read_to_string(&path)
                .map(DmValue::String)
                .map_err(|error| {
                    EcsVmError::Unsupported(format!(
                        "rust_g file_read {} failed: {error}",
                        path.display()
                    ))
                })
        })?
        .with_bevy_external_native("rust_g64", "file_write", 2, 2, |runtime, _, arguments| {
            let DmValue::String(contents) = &arguments[0] else {
                return Err(EcsVmError::Unsupported(
                    "rust_g file_write contents must be text".into(),
                ));
            };
            if contents.len() as u64 > MAX_RUST_G_FILE_BYTES {
                return Err(EcsVmError::Unsupported(format!(
                    "rust_g file_write exceeds {MAX_RUST_G_FILE_BYTES} byte limit"
                )));
            }
            let path = sandbox_path(runtime, &arguments[1])?;
            ensure_sandbox_write_parent(runtime, &path)?;
            std::fs::write(&path, contents).map_err(|error| {
                EcsVmError::Unsupported(format!(
                    "rust_g file_write {} failed: {error}",
                    path.display()
                ))
            })?;
            Ok(DmValue::String("true".into()))
        })?
        .with_bevy_external_native(
            "rust_g64",
            "dmi_read_metadata",
            1,
            1,
            |runtime, _, arguments| {
                let path =
                    ensure_existing_sandbox_path(runtime, sandbox_path(runtime, &arguments[0])?)?;
                let metadata = std::fs::metadata(&path).map_err(|error| {
                    EcsVmError::Unsupported(format!(
                        "rust_g dmi_read_metadata {} failed: {error}",
                        path.display()
                    ))
                })?;
                if metadata.len() > MAX_RUST_G_FILE_BYTES {
                    return Err(EcsVmError::Unsupported(format!(
                        "rust_g dmi_read_metadata exceeds {MAX_RUST_G_FILE_BYTES} byte limit"
                    )));
                }
                let bytes = std::fs::read(&path).map_err(|error| {
                    EcsVmError::Unsupported(format!(
                        "rust_g dmi_read_metadata {} failed: {error}",
                        path.display()
                    ))
                })?;
                let dmi = rustydream_resources::runtime::parse_dmi(
                    &bytes,
                    rustydream_resources::runtime::ResourceLimits::default(),
                )
                .map_err(|error| {
                    EcsVmError::Unsupported(format!(
                        "rust_g dmi_read_metadata {} failed: {error}",
                        path.display()
                    ))
                })?;
                let states = dmi
                    .states
                    .into_iter()
                    .map(|state| {
                        serde_json::json!({
                            "name": state.name,
                            "dirs": state.directions,
                            "frames": state.frames,
                            "delay": state.delays,
                            "loop": state.loop_count.unwrap_or(0),
                            "rewind": state.rewind,
                            "movement": state.movement,
                        })
                    })
                    .collect::<Vec<_>>();
                serde_json::to_string(&serde_json::json!({
                    "width": dmi.width.unwrap_or(32),
                    "height": dmi.height.unwrap_or(32),
                    "states": states,
                }))
                .map(DmValue::String)
                .map_err(|error| EcsVmError::Unsupported(error.to_string()))
            },
        )?
        .with_bevy_external_native(
            "rust_g64",
            "dmi_strip_metadata",
            1,
            1,
            |runtime, _, arguments| {
                let result = (|| -> Result<(), EcsVmError> {
                    let path = ensure_existing_sandbox_path(
                        runtime,
                        sandbox_path(runtime, &arguments[0])?,
                    )?;
                    let metadata = std::fs::metadata(&path).map_err(|error| {
                        EcsVmError::Unsupported(format!(
                            "rust_g dmi_strip_metadata {} failed: {error}",
                            path.display()
                        ))
                    })?;
                    if metadata.len() > MAX_RUST_G_FILE_BYTES {
                        return Err(EcsVmError::Unsupported(format!(
                            "rust_g dmi_strip_metadata exceeds {MAX_RUST_G_FILE_BYTES} byte limit"
                        )));
                    }
                    let limits = rustydream_resources::icon::IconLimits::default();
                    let image = rustydream_resources::icon::decode_png(
                        &std::fs::read(&path).map_err(|error| {
                            EcsVmError::Unsupported(format!(
                                "rust_g dmi_strip_metadata {} failed: {error}",
                                path.display()
                            ))
                        })?,
                        limits,
                    )
                    .map_err(|error| EcsVmError::Unsupported(error.to_string()))?;
                    let stripped = rustydream_resources::icon::encode_png(&image, limits)
                        .map_err(|error| EcsVmError::Unsupported(error.to_string()))?;
                    std::fs::write(&path, stripped).map_err(|error| {
                        EcsVmError::Unsupported(format!(
                            "rust_g dmi_strip_metadata {} failed: {error}",
                            path.display()
                        ))
                    })?;
                    Ok(())
                })();
                Ok(DmValue::String(match result {
                    Ok(()) => String::new(),
                    Err(error) => error.to_string(),
                }))
            },
        )?
        .with_bevy_external_native(
            "rust_g64",
            "iconforge_generate",
            6,
            6,
            |runtime, _, arguments| crate::iconforge::generate(runtime, arguments),
        )?
        .with_bevy_external_native(
            "rust_g64",
            "iconforge_generate_async",
            6,
            6,
            |runtime, world, arguments| crate::iconforge::generate_async(runtime, world, arguments),
        )?
        .with_bevy_external_native(
            "rust_g64",
            "iconforge_check",
            1,
            1,
            |_, world, arguments| crate::iconforge::check(world, arguments),
        )?
        .with_bevy_external_native("rust_g64", "iconforge_cleanup", 0, 0, |_, world, _| {
            Ok(crate::iconforge::cleanup(world))
        })?
        .with_bevy_external_native(
            "rust_g64",
            "iconforge_cache_valid",
            3,
            3,
            |runtime, _, arguments| crate::iconforge::cache_valid(runtime, arguments),
        )?
        .with_bevy_external_native(
            "rust_g64",
            "iconforge_cache_valid_async",
            3,
            3,
            |runtime, world, arguments| {
                crate::iconforge::cache_valid_async(runtime, world, arguments)
            },
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:verdigris_init_ffi",
            0,
            0,
            |_, world, _| {
                world.get_resource_or_insert_with(AuxmosState::default);
                Ok(DmValue::Null)
            },
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:verdigris_cleanup_ffi",
            0,
            0,
            |_, _, _| Ok(DmValue::Null),
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:verdigris_version_ffi",
            0,
            0,
            |_, _, _| Ok(DmValue::String("rustydream-verdigris 0.1".into())),
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:verdigris_allocator_diagnostics_ffi",
            0,
            0,
            |_, _, _| {
                Ok(DmValue::list(vec![
                    DmValue::Number(0.0),
                    DmValue::Number(0.0),
                ]))
            },
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:auxmos_diagnostics_ffi",
            0,
            0,
            |_, world, _| {
                let values = world
                    .get_resource::<AuxmosState>()
                    .map(|state| {
                        let mixtures = state.mixtures.len() as f64;
                        let turfs = state.atmosphere_turfs.len() as f64;
                        let dirty = state.dirty_mixtures.len() as f64;
                        let watched = state.watched_mixtures.len() as f64;
                        [
                            mixtures, mixtures, 0.0, 0.0, dirty, watched, turfs, turfs, 0.0, 0.0,
                            0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
                        ]
                    })
                    .unwrap_or([0.0; 17]);
                Ok(DmValue::list(
                    values.into_iter().map(DmValue::Number).collect(),
                ))
            },
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:process_turf_hook_ffi",
            2,
            2,
            |_, _, _| {
                // Turf publication is already reflected in AuxmosState. A
                // zero result tells SSair this bounded pass completed rather
                // than overtiming; the native spatial solver can replace this
                // compatibility pass without changing the DM ABI.
                Ok(DmValue::Number(0.0))
            },
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:finish_process_turfs_ffi",
            1,
            1,
            |_, _, _| Ok(DmValue::Number(0.0)),
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:atmos_callback_handle_ffi",
            1,
            1,
            |_, _, _| Ok(DmValue::Number(0.0)),
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:thread_running_hook_ffi",
            0,
            0,
            |_, _, _| Ok(DmValue::Number(0.0)),
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:finalize_gas_refs_ffi",
            0,
            0,
            |_, _, _| Ok(DmValue::Null),
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:update_reactions_ffi",
            0,
            0,
            |_, _, _| Ok(DmValue::Null),
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:process_heat_notify_ffi",
            1,
            1,
            |_, _, _| Ok(DmValue::Null),
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:verdigris_features_ffi",
            0,
            0,
            |_, _, _| Ok(DmValue::String("auxmos,bevy-native".into())),
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:configure_world_ffi",
            3,
            3,
            |_, world, arguments| {
                let dimension = |index: usize, name: &str| -> Result<u32, EcsVmError> {
                    let value = number(arguments[index].clone(), name)?;
                    if value < 0.0 || value > u32::MAX as f64 || value.fract() != 0.0 {
                        return Err(EcsVmError::Unsupported(format!(
                            "Auxmos world dimension {name} is invalid: {value}"
                        )));
                    }
                    Ok(value as u32)
                };
                let dimensions = (
                    dimension(0, "maxx")?,
                    dimension(1, "maxy")?,
                    dimension(2, "maxz")?,
                );
                world
                    .get_resource_or_insert_with(AuxmosState::default)
                    .world_dimensions = Some(dimensions);
                Ok(DmValue::Null)
            },
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:set_world_dims_ffi",
            2,
            2,
            |_, world, arguments| {
                let dimension = |index: usize, name: &str| -> Result<u32, EcsVmError> {
                    let value = number(arguments[index].clone(), name)?;
                    if value < 0.0 || value > u32::MAX as f64 || value.fract() != 0.0 {
                        return Err(EcsVmError::Unsupported(format!(
                            "Auxmos world dimension {name} is invalid: {value}"
                        )));
                    }
                    Ok(value as u32)
                };
                let dimensions = (
                    dimension(0, "maxx")?,
                    dimension(1, "maxy")?,
                    world
                        .get_resource::<AuxmosState>()
                        .and_then(|state| state.world_dimensions.map(|dims| dims.2))
                        .unwrap_or(1),
                );
                world
                    .get_resource_or_insert_with(AuxmosState::default)
                    .world_dimensions = Some(dimensions);
                Ok(DmValue::Null)
            },
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:register_gasmixture_hook_ffi",
            1,
            1,
            |runtime, world, arguments| {
                let DmValue::Entity(entity) = arguments[0] else {
                    return Err(EcsVmError::ExpectedEntity);
                };
                let volume = number(
                    runtime.load_field(world, entity, "initial_volume")?,
                    "initial_volume",
                )?;
                let handle = {
                    let mut state = world.get_resource_or_insert_with(AuxmosState::default);
                    if let Some(mixture) = state.mixtures.get(&entity) {
                        mixture.handle
                    } else {
                        state.next_mixture += 1;
                        let handle = state.next_mixture;
                        state.mixtures.insert(
                            entity,
                            AuxmosMixture {
                                handle,
                                volume,
                                temperature: 0.0,
                                moles: BTreeMap::new(),
                            },
                        );
                        handle
                    }
                };
                runtime.store_field(
                    world,
                    entity,
                    "_extools_pointer_gasmixture",
                    DmValue::Number(handle as f64),
                )?;
                Ok(DmValue::Null)
            },
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:unregister_gasmixture_hook_ffi",
            1,
            1,
            |runtime, world, arguments| {
                let DmValue::Entity(entity) = arguments[0] else {
                    return Err(EcsVmError::ExpectedEntity);
                };
                if let Some(mut state) = world.get_resource_mut::<AuxmosState>() {
                    state.mixtures.remove(&entity);
                }
                runtime.store_field(world, entity, "_extools_pointer_gasmixture", DmValue::Null)?;
                Ok(DmValue::Null)
            },
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:copy_from_hook_ffi",
            2,
            2,
            |_, world, arguments| {
                let destination = gas_mixture_entity(&arguments[0], "copy_from destination")?;
                let source = gas_mixture_entity(&arguments[1], "copy_from source")?;
                copy_gas_mixture_state(world, destination, source)?;
                Ok(DmValue::Null)
            },
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:return_temperature_hook_ffi",
            1,
            1,
            |_, world, arguments| {
                let entity = gas_mixture_entity(&arguments[0], "return_temperature")?;
                Ok(DmValue::Number(
                    world
                        .get_resource::<AuxmosState>()
                        .and_then(|state| state.mixtures.get(&entity))
                        .map(|mixture| mixture.temperature)
                        .unwrap_or(0.0),
                ))
            },
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:return_volume_hook_ffi",
            1,
            1,
            |_, world, arguments| {
                let entity = gas_mixture_entity(&arguments[0], "return_volume")?;
                Ok(DmValue::Number(
                    world
                        .get_resource::<AuxmosState>()
                        .and_then(|state| state.mixtures.get(&entity))
                        .map(|mixture| mixture.volume)
                        .unwrap_or(0.0),
                ))
            },
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:set_temperature_hook_ffi",
            2,
            2,
            |_, world, arguments| {
                let entity = gas_mixture_entity(&arguments[0], "set_temperature")?;
                let temperature = number(arguments[1].clone(), "temperature")?.max(2.7);
                let mut state = world.get_resource_or_insert_with(AuxmosState::default);
                let mixture = state.mixtures.get_mut(&entity).ok_or_else(|| {
                    EcsVmError::Unsupported("set_temperature used an unregistered mixture".into())
                })?;
                mixture.temperature = temperature;
                let handle = mixture.handle;
                mark_mixture_changed(&mut state, handle, 0xff);
                Ok(DmValue::Number(temperature))
            },
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:set_volume_hook_ffi",
            2,
            2,
            |_, world, arguments| {
                let entity = gas_mixture_entity(&arguments[0], "set_volume")?;
                let volume = number(arguments[1].clone(), "volume")?.max(0.0);
                let mut state = world.get_resource_or_insert_with(AuxmosState::default);
                let mixture = state.mixtures.get_mut(&entity).ok_or_else(|| {
                    EcsVmError::Unsupported("set_volume used an unregistered mixture".into())
                })?;
                mixture.volume = volume;
                let handle = mixture.handle;
                mark_mixture_changed(&mut state, handle, 0xff);
                Ok(DmValue::Number(volume))
            },
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:total_moles_hook_ffi",
            1,
            1,
            |_, world, arguments| {
                let entity = gas_mixture_entity(&arguments[0], "total_moles")?;
                let total = world
                    .get_resource::<AuxmosState>()
                    .and_then(|state| state.mixtures.get(&entity))
                    .map(|mixture| mixture.moles.values().sum())
                    .unwrap_or(0.0);
                Ok(DmValue::Number(total))
            },
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:return_pressure_hook_ffi",
            1,
            1,
            |_, world, arguments| {
                let entity = gas_mixture_entity(&arguments[0], "return_pressure")?;
                let pressure = world
                    .get_resource::<AuxmosState>()
                    .and_then(|state| state.mixtures.get(&entity))
                    .map(|mixture| {
                        if mixture.volume > 0.0 {
                            mixture.moles.values().sum::<f64>() * 8.31 * mixture.temperature
                                / mixture.volume
                        } else {
                            0.0
                        }
                    })
                    .unwrap_or(0.0);
                Ok(DmValue::Number(pressure))
            },
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:get_moles_hook_ffi",
            2,
            2,
            |_, world, arguments| {
                let entity = gas_mixture_entity(&arguments[0], "get_moles")?;
                let gas = gas_id(&arguments[1], "get_moles")?;
                let moles = world
                    .get_resource::<AuxmosState>()
                    .and_then(|state| state.mixtures.get(&entity))
                    .and_then(|mixture| mixture.moles.get(&gas))
                    .copied()
                    .unwrap_or(0.0);
                Ok(DmValue::Number(moles))
            },
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:set_moles_hook_ffi",
            3,
            3,
            |_, world, arguments| {
                let entity = gas_mixture_entity(&arguments[0], "set_moles")?;
                let gas = gas_id(&arguments[1], "set_moles")?;
                let moles = number(arguments[2].clone(), "moles")?.max(0.0);
                let mut state = world.get_resource_or_insert_with(AuxmosState::default);
                let mixture = state.mixtures.get_mut(&entity).ok_or_else(|| {
                    EcsVmError::Unsupported("set_moles used an unregistered mixture".into())
                })?;
                if moles == 0.0 {
                    mixture.moles.remove(&gas);
                } else {
                    mixture.moles.insert(gas, moles);
                }
                let handle = mixture.handle;
                mark_mixture_changed(&mut state, handle, 0xff);
                Ok(DmValue::Number(moles))
            },
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:adjust_moles_hook_ffi",
            3,
            3,
            |_, world, arguments| {
                let entity = gas_mixture_entity(&arguments[0], "adjust_moles")?;
                let gas = gas_id(&arguments[1], "adjust_moles")?;
                let delta = number(arguments[2].clone(), "moles")?;
                let mut state = world.get_resource_or_insert_with(AuxmosState::default);
                let mixture = state.mixtures.get_mut(&entity).ok_or_else(|| {
                    EcsVmError::Unsupported("adjust_moles used an unregistered mixture".into())
                })?;
                let moles = (mixture.moles.get(&gas).copied().unwrap_or(0.0) + delta).max(0.0);
                if moles == 0.0 {
                    mixture.moles.remove(&gas);
                } else {
                    mixture.moles.insert(gas, moles);
                }
                let handle = mixture.handle;
                mark_mixture_changed(&mut state, handle, 0xff);
                Ok(DmValue::Number(moles))
            },
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:hook_register_gas_ffi",
            1,
            1,
            |runtime, world, arguments| {
                register_gas(runtime, world, &arguments[0])?;
                Ok(DmValue::Null)
            },
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:hook_init_ffi",
            1,
            1,
            |runtime, world, arguments| {
                let DmValue::Entity(registry) = arguments[0] else {
                    return Err(EcsVmError::ExpectedEntity);
                };
                let datums = runtime.load_field(world, registry, "datums")?;
                let list = match datums {
                    DmValue::List(list) | DmValue::AssociativeList(list) => list,
                    _ => return Err(EcsVmError::ExpectedList),
                };
                for key in list.values() {
                    let gas = list.get(&key);
                    register_gas(runtime, world, &gas)?;
                }
                world
                    .get_resource_or_insert_with(AuxmosState::default)
                    .initialized = true;
                Ok(DmValue::Number(1.0))
            },
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:pipenet_topology_batch_ffi",
            1,
            1,
            |_, world, arguments| {
                let DmValue::String(operations) = &arguments[0] else {
                    return Err(EcsVmError::Unsupported(
                        "pipenet topology operations must be text".into(),
                    ));
                };
                apply_pipe_topology_batch(world, operations)
            },
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:pipenet_publish_regions_ffi",
            1,
            1,
            |_, world, arguments| {
                let DmValue::String(publications) = &arguments[0] else {
                    return Err(EcsVmError::Unsupported(
                        "pipenet publications must be text".into(),
                    ));
                };
                publish_pipe_regions(world, publications)
            },
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:watch_dirty_gas_mixture_ffi",
            2,
            2,
            |_, world, arguments| {
                let handle = gas_mixture_handle(&arguments[0], "watch_dirty_gas_mixture")?;
                let mask = number(arguments[1].clone(), "interest_mask")? as u8;
                world
                    .get_resource_or_insert_with(AuxmosState::default)
                    .watched_mixtures
                    .insert(handle, mask);
                Ok(DmValue::Null)
            },
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:unwatch_dirty_gas_mixture_ffi",
            1,
            1,
            |_, world, arguments| {
                let handle = gas_mixture_handle(&arguments[0], "unwatch_dirty_gas_mixture")?;
                let mut state = world.get_resource_or_insert_with(AuxmosState::default);
                state.watched_mixtures.remove(&handle);
                state.dirty_mixtures.remove(&handle);
                Ok(DmValue::Null)
            },
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:drain_dirty_gas_mixtures_ffi",
            0,
            0,
            |_, world, _| Ok(drain_dirty_gas_mixtures(world, false)),
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:drain_dirty_gas_observations_ffi",
            0,
            0,
            |_, world, _| Ok(drain_dirty_gas_mixtures(world, true)),
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:hook_register_turf_ffi",
            2,
            2,
            |runtime, world, arguments| {
                let DmValue::Entity(turf) = arguments[0] else {
                    return Err(EcsVmError::ExpectedEntity);
                };
                let flags = number(arguments[1].clone(), "simulation flags")? as i32;
                register_atmosphere_turf(runtime, world, turf, flags)?;
                Ok(DmValue::Null)
            },
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:hook_register_turfs_bulk_ffi",
            2,
            2,
            |runtime, world, arguments| {
                let turfs = match &arguments[0] {
                    DmValue::List(list) | DmValue::AssociativeList(list) => list.values(),
                    _ => return Err(EcsVmError::ExpectedList),
                };
                let flags = number(arguments[1].clone(), "simulation flags")? as i32;
                for value in turfs {
                    if let DmValue::Entity(turf) = value {
                        register_atmosphere_turf(runtime, world, turf, flags)?;
                    }
                }
                Ok(DmValue::Null)
            },
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:hook_infos_ffi",
            1,
            1,
            |runtime, world, arguments| {
                let DmValue::Entity(turf) = arguments[0] else {
                    return Err(EcsVmError::ExpectedEntity);
                };
                update_atmosphere_adjacency(runtime, world, turf)?;
                Ok(DmValue::Null)
            },
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:hook_infos_bulk_ffi",
            1,
            1,
            |runtime, world, arguments| {
                let turfs = match &arguments[0] {
                    DmValue::List(list) | DmValue::AssociativeList(list) => list.values(),
                    _ => return Err(EcsVmError::ExpectedList),
                };
                for value in turfs {
                    if let DmValue::Entity(turf) = value {
                        update_atmosphere_adjacency(runtime, world, turf)?;
                    }
                }
                Ok(DmValue::Null)
            },
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:topology_matches_ffi",
            1,
            1,
            |runtime, world, arguments| {
                let DmValue::Entity(turf) = arguments[0] else {
                    return Err(EcsVmError::ExpectedEntity);
                };
                let expected = atmosphere_adjacency(runtime, world, turf);
                let matches = world
                    .get_resource::<AuxmosState>()
                    .and_then(|state| state.atmosphere_turfs.get(&turf))
                    .is_some_and(|node| node.adjacency == expected);
                Ok(DmValue::Number(f64::from(matches)))
            },
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:turf_active_hook_ffi",
            1,
            1,
            |_, world, arguments| {
                let DmValue::Entity(turf) = arguments[0] else {
                    return Err(EcsVmError::ExpectedEntity);
                };
                let active = world
                    .get_resource::<AuxmosState>()
                    .and_then(|state| state.atmosphere_turfs.get(&turf))
                    .is_some_and(|node| !node.blocked && node.flags != 0 && node.mixture.is_some());
                Ok(DmValue::Number(f64::from(active)))
            },
        )?
        .with_bevy_external_native(
            "verdigris",
            "byond:hook_air_revision_ffi",
            1,
            1,
            |_, world, arguments| {
                let DmValue::Entity(turf) = arguments[0] else {
                    return Err(EcsVmError::ExpectedEntity);
                };
                let revision = world
                    .get_resource::<AuxmosState>()
                    .and_then(|state| {
                        let handle = state.atmosphere_turfs.get(&turf)?.mixture?;
                        state.mixture_revisions.get(&handle).copied()
                    })
                    .unwrap_or(0);
                Ok(DmValue::Number(revision as f64))
            },
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustydream_ir::Program;
    use rustydream_resources::icon::{IconImage, IconLimits, encode_png};

    #[test]
    fn pipenet_batch_materializes_connected_regions_and_accepts_publication() {
        let mut world = World::new();
        let result =
            apply_pipe_topology_batch(&mut world, "5,0,0,0;1,1,10,100;1,2,11,200;3,1,2,0;")
                .unwrap();
        let DmValue::List(result) = result else {
            panic!("expected topology list, got {result:?}");
        };
        let values = result.values();
        assert_eq!(values[1], DmValue::Number(2.0));
        assert_eq!(values[2], DmValue::Number(0.0));
        assert_eq!(values[3], DmValue::Number(2.0));
        assert_eq!(values[4], DmValue::Number(300.0));
        assert_eq!(values[5..7], [DmValue::Number(1.0), DmValue::Number(2.0)]);
        let region = match values[0] {
            DmValue::Number(value) => value as u32,
            ref value => panic!("expected numeric region, got {value:?}"),
        };
        assert_eq!(
            publish_pipe_regions(&mut world, &format!("{region},50,300,2,10,1,11,1;")).unwrap(),
            DmValue::Number(1.0)
        );
        assert_eq!(
            world.resource::<AuxmosState>().pipe_topology.regions[&region].mixture,
            50
        );
    }

    #[test]
    fn dirty_gas_observation_has_the_documented_thirteen_value_stride() {
        let mut world = World::new();
        let entity = world.spawn_empty().id();
        let mut state = AuxmosState::default();
        state.mixtures.insert(
            entity,
            AuxmosMixture {
                handle: 7,
                volume: 2500.0,
                temperature: 300.0,
                moles: BTreeMap::from([
                    ("/datum/gas/oxygen".into(), 20.0),
                    ("/datum/gas/carbon_dioxide".into(), 1.0),
                ]),
            },
        );
        state.mixture_revisions.insert(7, 3);
        state.dirty_mixtures.insert(7, 5);
        world.insert_resource(state);

        let DmValue::List(observation) = drain_dirty_gas_mixtures(&mut world, true) else {
            unreachable!();
        };
        let values = observation.values();
        assert_eq!(values.len(), 13);
        assert_eq!(values[0], DmValue::Number(7.0));
        assert_eq!(values[1], DmValue::Number(5.0));
        assert_eq!(values[2], DmValue::Number(3.0));
        assert_eq!(values[6], DmValue::Number(20.0));
        assert_eq!(values[7], DmValue::Number(1.0));
        assert_eq!(values[12], DmValue::Number(21.0));
        assert!(world.resource::<AuxmosState>().dirty_mixtures.is_empty());
    }

    #[test]
    fn gas_copy_preserves_destination_identity_and_clones_physical_state() {
        let mut world = World::new();
        let source = world.spawn_empty().id();
        let destination = world.spawn_empty().id();
        let mut state = AuxmosState::default();
        state.mixtures.insert(
            source,
            AuxmosMixture {
                handle: 7,
                volume: 2500.0,
                temperature: 293.15,
                moles: BTreeMap::from([("/datum/gas/oxygen".into(), 20.0)]),
            },
        );
        state.mixtures.insert(
            destination,
            AuxmosMixture {
                handle: 8,
                volume: 1.0,
                temperature: 0.0,
                moles: BTreeMap::new(),
            },
        );
        world.insert_resource(state);

        copy_gas_mixture_state(&mut world, destination, source).unwrap();

        let state = world.resource::<AuxmosState>();
        let copied = &state.mixtures[&destination];
        assert_eq!(copied.handle, 8);
        assert_eq!(copied.volume, 2500.0);
        assert_eq!(copied.temperature, 293.15);
        assert_eq!(copied.moles["/datum/gas/oxygen"], 20.0);
        assert_eq!(state.mixture_revisions[&8], 1);
    }

    #[test]
    fn startup_natives_provide_diagnostics_and_strip_png_metadata() {
        let project = tempfile::tempdir().unwrap();
        let path = project.path().join("minimap.png");
        let limits = IconLimits::default();
        let image = IconImage::new(2, 1, vec![255; 8], limits).unwrap();
        std::fs::write(&path, encode_png(&image, limits).unwrap()).unwrap();
        let runtime = install_auxmos_startup_natives(
            MetadataRuntime::from_program(&Program::default()).unwrap(),
        )
        .unwrap()
        .with_external_project_root(project.path())
        .unwrap();
        let mut world = World::new();

        assert_eq!(
            runtime
                .external_call(
                    &mut world,
                    "rust_g64",
                    "dmi_strip_metadata",
                    vec![DmValue::String("minimap.png".into())],
                )
                .unwrap(),
            DmValue::String(String::new())
        );
        let DmValue::List(allocator) = runtime
            .external_call(
                &mut world,
                "verdigris",
                "byond:verdigris_allocator_diagnostics_ffi",
                vec![],
            )
            .unwrap()
        else {
            panic!("allocator diagnostics must return a list")
        };
        assert_eq!(allocator.len(), 2);
        let DmValue::List(auxmos) = runtime
            .external_call(
                &mut world,
                "verdigris",
                "byond:auxmos_diagnostics_ffi",
                vec![],
            )
            .unwrap()
        else {
            panic!("Auxmos diagnostics must return a list")
        };
        assert_eq!(auxmos.len(), 17);
        assert_eq!(
            rustydream_resources::icon::decode_png(&std::fs::read(path).unwrap(), limits)
                .unwrap()
                .rgba(),
            image.rgba()
        );
    }
}
