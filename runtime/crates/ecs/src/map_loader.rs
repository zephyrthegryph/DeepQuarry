//! Bounded instantiation of compiler-independent map data into the ECS world.
//!
//! Constructors are returned as a deferred queue: publishing a complete map
//! and its containment graph must happen before arbitrary, suspending DM code.

use crate::{DmValue, EcsVm, EcsVmError, constant_value};
use bevy_ecs::prelude::*;
use rustydream_ir::{Map, MapBlock, MapObject, Program};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MapPosition {
    pub map: u32,
    pub x: u32,
    pub y: u32,
    pub z: u32,
}

#[derive(Resource, Default)]
pub(crate) struct TurfIndex(pub BTreeMap<(u32, u32, u32), Entity>);

/// The turf at 1-based map coordinates, if the map loader placed one there.
pub fn turf_at(world: &World, x: u32, y: u32, z: u32) -> Option<Entity> {
    world.get_resource::<TurfIndex>()?.0.get(&(x, y, z)).copied()
}

/// The 1-based `(x, y, z)` of `entity` when it is a turf the map loader placed.
pub fn turf_coordinates(world: &World, entity: Entity) -> Option<(u32, u32, u32)> {
    if world.get::<MapObjectKind>(entity) != Some(&MapObjectKind::Turf) {
        return None;
    }
    world.get::<MapPosition>(entity).map(|position| position.world_key())
}

/// `(maxx, maxy, maxz)` of the placed turfs, and how many there are (a caller caching the extent re-reads it when
/// the count changes).
pub fn turf_extent(world: &World) -> Option<([u32; 3], usize)> {
    let index = world.get_resource::<TurfIndex>()?;
    let mut extent = [0u32; 3];
    for &(x, y, z) in index.0.keys() {
        extent = [extent[0].max(x), extent[1].max(y), extent[2].max(z)];
    }
    (!index.0.is_empty()).then_some((extent, index.0.len()))
}

impl MapPosition {
    /// BYOND/DM exposes one global coordinate space. `map` records which
    /// compiled map supplied the cell, but is not part of `locate(x,y,z)` or
    /// movement identity because OpenDream has already applied each DMM's
    /// cumulative z offset.
    pub const fn world_key(self) -> (u32, u32, u32) {
        (self.x, self.y, self.z)
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapObjectKind {
    Area,
    Turf,
    Object,
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DmLocation(pub Option<Entity>);

#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct DmContents(pub Vec<Entity>);

/// An area can cover many cells and therefore deliberately has no singular
/// `MapPosition`.
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct AreaCells(pub Vec<MapPosition>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PendingConstructor {
    pub entity: Entity,
    pub type_id: u32,
    pub kind: MapObjectKind,
    /// Compiler-generated instance-variable initializer.
    pub initializer: Option<u32>,
    /// Most-derived statically known `New` implementation.
    pub new_procedure: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MapLoadLimits {
    pub max_cells: usize,
    pub max_entities: usize,
}

impl Default for MapLoadLimits {
    fn default() -> Self {
        Self {
            max_cells: 1_000_000,
            max_entities: 4_000_000,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EcsStorageReport {
    pub entities: usize,
    pub archetypes: usize,
    pub registered_components: usize,
}

impl EcsStorageReport {
    pub fn capture(world: &World) -> Self {
        Self {
            entities: world.iter_entities().count(),
            archetypes: world.archetypes().len(),
            registered_components: world.components().len(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapLoadReport {
    pub cells: usize,
    pub areas: usize,
    pub turfs: usize,
    pub objects: usize,
    pub before: EcsStorageReport,
    pub after: EcsStorageReport,
    pub constructors: Vec<PendingConstructor>,
}

impl MapLoadReport {
    pub fn entities_created(&self) -> usize {
        self.areas + self.turfs + self.objects
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgramMapLoadReport {
    pub maps: Vec<MapLoadReport>,
    pub default_grid: Option<MapLoadReport>,
    /// BYOND creates one object for every defined area type. Types with no map
    /// cells are off-map rooms whose `AreaCells` collection is empty.
    pub off_map_areas: Vec<PendingConstructor>,
    /// Constructors in BYOND-observable phase order across every source map
    /// and the completed default grid.
    pub constructors: Vec<PendingConstructor>,
    pub before: EcsStorageReport,
    pub after: EcsStorageReport,
}

impl ProgramMapLoadReport {
    pub fn cells(&self) -> usize {
        self.maps.iter().map(|report| report.cells).sum::<usize>()
            + self.default_grid.as_ref().map_or(0, |report| report.cells)
    }

    pub fn entities_created(&self) -> usize {
        self.maps
            .iter()
            .map(MapLoadReport::entities_created)
            .sum::<usize>()
            + self
                .default_grid
                .as_ref()
                .map_or(0, MapLoadReport::entities_created)
            + self.off_map_areas.len()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum MapLoadError {
    #[error("map cell limit exceeded: limit {limit}, attempted at least {attempted}")]
    CellLimit { limit: usize, attempted: usize },
    #[error("map entity limit exceeded: limit {limit}, attempted at least {attempted}")]
    EntityLimit { limit: usize, attempted: usize },
    #[error("map block at ({x},{y},{z}) expects {expected} cells but contains {actual}")]
    InvalidBlock {
        x: u32,
        y: u32,
        z: u32,
        expected: usize,
        actual: usize,
    },
    #[error("map block references unknown cell definition `{0}`")]
    UnknownCell(String),
    #[error("map coordinate overflow")]
    CoordinateOverflow,
    #[error("multiple compiled maps define turf coordinate ({x},{y},{z})")]
    DuplicateTurfCoordinate { x: u32, y: u32, z: u32 },
    #[error("world.{field} is not an {expected} type path: {value:?}")]
    InvalidWorldDefault {
        field: &'static str,
        expected: &'static str,
        value: DmValue,
    },
    #[error("containment cycle involving entity {0:?}")]
    ContainmentCycle(Entity),
    #[error("entity {0:?} cannot contain DM objects")]
    NotAContainer(Entity),
    #[error(transparent)]
    Vm(#[from] EcsVmError),
}

/// Allocate a map's area, turf, and placed object instances in row-major block
/// order. Bounds are checked before mutation so limit/shape failures are atomic.
pub fn instantiate_map(
    vm: &mut EcsVm,
    map_index: u32,
    map: &Map,
    limits: MapLoadLimits,
) -> Result<MapLoadReport, MapLoadError> {
    instantiate_map_with_areas(vm, map_index, map, limits, &mut Vec::new())
}

fn instantiate_map_with_areas(
    vm: &mut EcsVm,
    map_index: u32,
    map: &Map,
    limits: MapLoadLimits,
    areas: &mut Vec<(MapObject, Entity)>,
) -> Result<MapLoadReport, MapLoadError> {
    let mut cell_count = 0usize;
    let mut entity_count = 0usize;
    let mut distinct_areas: Vec<&MapObject> = Vec::new();
    for block in &map.blocks {
        let expected = (block.width as usize)
            .checked_mul(block.height as usize)
            .ok_or(MapLoadError::CoordinateOverflow)?;
        if expected != block.cells.len() {
            return Err(MapLoadError::InvalidBlock {
                x: block.x,
                y: block.y,
                z: block.z,
                expected,
                actual: block.cells.len(),
            });
        }
        cell_count = cell_count
            .checked_add(expected)
            .ok_or(MapLoadError::CoordinateOverflow)?;
        if cell_count > limits.max_cells {
            return Err(MapLoadError::CellLimit {
                limit: limits.max_cells,
                attempted: cell_count,
            });
        }
        for key in &block.cells {
            let definition = map
                .cell_definitions
                .get(key)
                .ok_or_else(|| MapLoadError::UnknownCell(key.clone()))?;
            if let Some(area) = &definition.area {
                if !distinct_areas.iter().any(|known| *known == area) {
                    distinct_areas.push(area);
                    entity_count = entity_count
                        .checked_add(1)
                        .ok_or(MapLoadError::CoordinateOverflow)?;
                }
            }
            entity_count = entity_count
                .checked_add(usize::from(definition.turf.is_some()) + definition.objects.len())
                .ok_or(MapLoadError::CoordinateOverflow)?;
            if entity_count > limits.max_entities {
                return Err(MapLoadError::EntityLimit {
                    limit: limits.max_entities,
                    attempted: entity_count,
                });
            }
        }
    }

    let before = EcsStorageReport::capture(vm.world());
    let mut report = MapLoadReport {
        cells: cell_count,
        areas: 0,
        turfs: 0,
        objects: 0,
        before,
        after: EcsStorageReport::default(),
        constructors: Vec::new(),
    };
    let mut created = Vec::with_capacity(entity_count);
    let area_count_before = areas.len();
    let result = (|| {
        for block in &map.blocks {
            for (index, key) in block.cells.iter().enumerate() {
                let x = block
                    .x
                    .checked_add((index % block.width as usize) as u32)
                    .ok_or(MapLoadError::CoordinateOverflow)?;
                // DMM rows are serialized from the highest Y down. OpenDream
                // applies `block.Y + block.Height - row - 1`; DM coordinates
                // themselves remain bottom-up.
                let row = (index / block.width as usize) as u32;
                let y = block
                    .y
                    .checked_add(
                        block
                            .height
                            .checked_sub(row + 1)
                            .ok_or(MapLoadError::CoordinateOverflow)?,
                    )
                    .ok_or(MapLoadError::CoordinateOverflow)?;
                let position = MapPosition {
                    map: map_index,
                    x,
                    y,
                    z: block.z,
                };
                let definition = &map.cell_definitions[key];
                let area = if let Some(object) = &definition.area {
                    if let Some((_, entity)) = areas.iter().find(|(known, _)| known == object) {
                        vm.world_mut()
                            .get_mut::<AreaCells>(*entity)
                            .unwrap()
                            .0
                            .push(position);
                        Some(*entity)
                    } else {
                        let entity = spawn_map_object(vm, object, None, MapObjectKind::Area)?;
                        vm.world_mut()
                            .get_mut::<AreaCells>(entity)
                            .unwrap()
                            .0
                            .push(position);
                        created.push(entity);
                        areas.push((object.clone(), entity));
                        report
                            .constructors
                            .push(pending(entity, object, MapObjectKind::Area));
                        report.areas += 1;
                        Some(entity)
                    }
                } else {
                    None
                };
                let turf = if let Some(object) = &definition.turf {
                    let entity = spawn_map_object(vm, object, Some(position), MapObjectKind::Turf)?;
                    created.push(entity);
                    report
                        .constructors
                        .push(pending(entity, object, MapObjectKind::Turf));
                    if let Some(area) = area {
                        set_initial_location_unchecked_unique(vm.world_mut(), entity, area)?;
                    }
                    report.turfs += 1;
                    Some(entity)
                } else {
                    None
                };
                for object in &definition.objects {
                    let entity =
                        spawn_map_object(vm, object, Some(position), MapObjectKind::Object)?;
                    created.push(entity);
                    report
                        .constructors
                        .push(pending(entity, object, MapObjectKind::Object));
                    if let Some(turf) = turf {
                        set_initial_location_unchecked_unique(vm.world_mut(), entity, turf)?;
                    }
                    report.objects += 1;
                }
            }
        }
        Ok(())
    })();
    if let Err(error) = result {
        for entity in created.into_iter().rev() {
            if let Some(position) = vm.world().get::<MapPosition>(entity).copied()
                && vm.world().get::<MapObjectKind>(entity) == Some(&MapObjectKind::Turf)
            {
                vm.world_mut()
                    .resource_mut::<TurfIndex>()
                    .0
                    .remove(&position.world_key());
            }
            vm.world_mut().despawn(entity);
        }
        areas.truncate(area_count_before);
        return Err(error);
    }
    // Constructor execution is deferred, but its deterministic phase order is
    // part of the loader contract: areas publish first, then turfs, then their
    // initially contained movable objects.
    report
        .constructors
        .sort_by_key(|constructor| constructor_rank(constructor.kind));
    report.after = EcsStorageReport::capture(vm.world());
    Ok(report)
}

/// Instantiate every map in a compiled program under one aggregate budget.
pub fn instantiate_program_maps(
    vm: &mut EcsVm,
    program: &Program,
    limits: MapLoadLimits,
) -> Result<ProgramMapLoadReport, MapLoadError> {
    let started = std::time::Instant::now();
    let before = EcsStorageReport::capture(vm.world());
    let max_x = program.maps.iter().map(|map| map.max_x).max().unwrap_or(0);
    let max_y = program.maps.iter().map(|map| map.max_y).max().unwrap_or(0);
    let max_z = program.maps.iter().map(|map| map.max_z).max().unwrap_or(0);
    let world_cells = usize::try_from(
        u64::from(max_x)
            .checked_mul(u64::from(max_y))
            .and_then(|value| value.checked_mul(u64::from(max_z)))
            .ok_or(MapLoadError::CoordinateOverflow)?,
    )
    .map_err(|_| MapLoadError::CoordinateOverflow)?;
    let mut source_cells = 0usize;
    let mut total_entities = 0usize;
    let area_type_ids = program
        .types
        .iter()
        .filter(|ty| ty.path == "/area" || ty.path.starts_with("/area/"))
        .filter_map(|ty| ty.id)
        .collect::<BTreeSet<_>>();
    let mapped_area_type_ids = program
        .maps
        .iter()
        .flat_map(|map| map.cell_definitions.values())
        .filter_map(|definition| definition.area.as_ref().map(|area| area.type_id))
        .collect::<BTreeSet<_>>();
    let off_map_area_upper_bound = area_type_ids.difference(&mapped_area_type_ids).count();
    for map in &program.maps {
        let (cells, entities) = map_requirements(map)?;
        source_cells = source_cells
            .checked_add(cells)
            .ok_or(MapLoadError::CoordinateOverflow)?;
        total_entities = total_entities
            .checked_add(entities)
            .ok_or(MapLoadError::CoordinateOverflow)?;
        if source_cells > world_cells {
            return Err(MapLoadError::CoordinateOverflow);
        }
        if world_cells > limits.max_cells {
            return Err(MapLoadError::CellLimit {
                limit: limits.max_cells,
                attempted: world_cells,
            });
        }
        if total_entities > limits.max_entities {
            return Err(MapLoadError::EntityLimit {
                limit: limits.max_entities,
                attempted: total_entities,
            });
        }
    }
    total_entities = total_entities
        .checked_add(off_map_area_upper_bound)
        .ok_or(MapLoadError::CoordinateOverflow)?;
    if total_entities > limits.max_entities {
        return Err(MapLoadError::EntityLimit {
            limit: limits.max_entities,
            attempted: total_entities,
        });
    }
    let mut reports: Vec<MapLoadReport> = Vec::with_capacity(program.maps.len());
    eprintln!(
        "MAP_LOAD_PROGRESS phase=preflight maps={} cells={} entities={} elapsed_ms={}",
        program.maps.len(),
        world_cells,
        total_entities,
        started.elapsed().as_millis()
    );
    let types_by_id: BTreeMap<u32, _> = program
        .types
        .iter()
        .filter_map(|ty| ty.id.map(|id| (id, ty)))
        .collect();
    let mut constructor_metadata: BTreeMap<u32, (Option<u32>, Option<u32>)> = BTreeMap::new();
    let mut remaining_cells = limits.max_cells;
    let mut remaining_entities = limits.max_entities;
    let mut shared_areas: Vec<(MapObject, Entity)> = Vec::new();
    for (index, map) in program.maps.iter().enumerate() {
        let map_started = std::time::Instant::now();
        let mut report = match instantiate_map_with_areas(
            vm,
            index as u32,
            map,
            MapLoadLimits {
                max_cells: remaining_cells,
                max_entities: remaining_entities,
            },
            &mut shared_areas,
        ) {
            Ok(report) => report,
            Err(error) => {
                rollback_reports(vm, &reports);
                return Err(error);
            }
        };
        for constructor in &mut report.constructors {
            let metadata = *constructor_metadata
                .entry(constructor.type_id)
                .or_insert_with(|| {
                    let initializer =
                        resolve_initializer_indexed(&types_by_id, constructor.type_id);
                    let new_procedure =
                        resolve_procedure_indexed(&types_by_id, constructor.type_id, "New");
                    (initializer, new_procedure)
                });
            constructor.initializer = metadata.0;
            constructor.new_procedure = metadata.1;
        }
        remaining_cells -= report.cells;
        remaining_entities -= report.entities_created();
        reports.push(report);
        let report = reports.last().unwrap();
        eprintln!(
            "MAP_LOAD_PROGRESS phase=map_complete map={} cells={} areas={} turfs={} objects={} constructors={} entities_per_sec={:.0} elapsed_ms={}",
            index,
            report.cells,
            report.areas,
            report.turfs,
            report.objects,
            report.constructors.len(),
            report.entities_created() as f64 / map_started.elapsed().as_secs_f64().max(0.001),
            map_started.elapsed().as_millis()
        );
    }
    let missing_cells = world_cells
        .checked_sub(source_cells)
        .ok_or(MapLoadError::CoordinateOverflow)?;
    let mut default_grid = None;
    if missing_cells != 0 {
        let default_area = default_world_atom_type(vm, program, "area", "/area")?;
        let default_turf = default_world_atom_type(vm, program, "turf", "/turf")?;
        let mut blocks = Vec::with_capacity(missing_cells);
        for z in 1..=max_z {
            for y in 1..=max_y {
                for x in 1..=max_x {
                    if vm.locate_turf(x, y, z).is_none() {
                        blocks.push(MapBlock {
                            x,
                            y,
                            z,
                            width: 1,
                            height: 1,
                            cells: vec!["__rustydream_default".into()],
                        });
                    }
                }
            }
        }
        if blocks.len() != missing_cells {
            return Err(MapLoadError::CoordinateOverflow);
        }
        let map = Map {
            name: Some("<default world grid>".into()),
            max_x,
            max_y,
            max_z,
            cell_definitions: BTreeMap::from([(
                "__rustydream_default".into(),
                rustydream_ir::MapCellDefinition {
                    name: "__rustydream_default".into(),
                    area: Some(MapObject {
                        type_id: default_area,
                        variable_overrides: BTreeMap::new(),
                    }),
                    turf: Some(MapObject {
                        type_id: default_turf,
                        variable_overrides: BTreeMap::new(),
                    }),
                    objects: Vec::new(),
                },
            )]),
            blocks,
            cells: Vec::new(),
        };
        let report = match instantiate_map_with_areas(
            vm,
            u32::MAX,
            &map,
            MapLoadLimits {
                max_cells: remaining_cells,
                max_entities: remaining_entities,
            },
            &mut shared_areas,
        ) {
            Ok(report) => report,
            Err(error) => {
                rollback_reports(vm, &reports);
                return Err(error);
            }
        };
        default_grid = Some(report);
    }
    let represented_area_types = shared_areas
        .iter()
        .map(|(object, _)| object.type_id)
        .collect::<BTreeSet<_>>();
    let mut off_map_areas =
        Vec::with_capacity(area_type_ids.difference(&represented_area_types).count());
    for type_id in area_type_ids.difference(&represented_area_types).copied() {
        let object = MapObject {
            type_id,
            variable_overrides: BTreeMap::new(),
        };
        match spawn_map_object(vm, &object, None, MapObjectKind::Area) {
            Ok(entity) => {
                let mut constructor = pending(entity, &object, MapObjectKind::Area);
                let metadata = *constructor_metadata.entry(type_id).or_insert_with(|| {
                    let initializer = resolve_initializer_indexed(&types_by_id, type_id);
                    let new_procedure = resolve_procedure_indexed(&types_by_id, type_id, "New");
                    (initializer, new_procedure)
                });
                constructor.initializer = metadata.0;
                constructor.new_procedure = metadata.1;
                off_map_areas.push(constructor);
            }
            Err(error) => {
                for constructor in off_map_areas.iter().rev() {
                    vm.world_mut().despawn(constructor.entity);
                }
                if let Some(report) = &default_grid {
                    rollback_reports(vm, std::slice::from_ref(report));
                }
                rollback_reports(vm, &reports);
                return Err(error);
            }
        }
    }
    vm.set_world_dimensions(max_x, max_y, max_z)?;
    let mut constructors = reports
        .iter()
        .flat_map(|report| report.constructors.iter().copied())
        .chain(
            default_grid
                .iter()
                .flat_map(|report| report.constructors.iter().copied()),
        )
        .chain(off_map_areas.iter().copied())
        .collect::<Vec<_>>();
    for constructor in &mut constructors {
        let metadata = *constructor_metadata
            .entry(constructor.type_id)
            .or_insert_with(|| {
                let initializer = resolve_initializer_indexed(&types_by_id, constructor.type_id);
                let new_procedure =
                    resolve_procedure_indexed(&types_by_id, constructor.type_id, "New");
                (initializer, new_procedure)
            });
        constructor.initializer = metadata.0;
        constructor.new_procedure = metadata.1;
    }
    order_constructors(vm.world(), &mut constructors);
    Ok(ProgramMapLoadReport {
        maps: reports,
        default_grid,
        off_map_areas,
        constructors,
        before,
        after: EcsStorageReport::capture(vm.world()),
    })
}

fn rollback_reports(vm: &mut EcsVm, reports: &[MapLoadReport]) {
    for report in reports.iter().rev() {
        for constructor in report.constructors.iter().rev() {
            if let Some(position) = vm.world().get::<MapPosition>(constructor.entity).copied()
                && constructor.kind == MapObjectKind::Turf
            {
                vm.world_mut()
                    .resource_mut::<TurfIndex>()
                    .0
                    .remove(&position.world_key());
            }
            vm.world_mut().despawn(constructor.entity);
        }
    }
}

fn default_world_atom_type(
    vm: &EcsVm,
    program: &Program,
    field: &'static str,
    base_path: &'static str,
) -> Result<u32, MapLoadError> {
    let base = program
        .types
        .iter()
        .find(|ty| ty.path == base_path)
        .and_then(|ty| ty.id)
        .ok_or(MapLoadError::InvalidWorldDefault {
            field,
            expected: base_path,
            value: DmValue::Null,
        })?;
    let value = match vm.world_entity().map(|world| vm.load_field(world, field)) {
        Some(Ok(value)) => value,
        Some(Err(EcsVmError::UnknownField(_))) | None => DmValue::Null,
        Some(Err(error)) => return Err(error.into()),
    };
    match value {
        DmValue::Type(type_id) if vm.runtime_is_subtype(type_id, base) => Ok(type_id),
        DmValue::Null | DmValue::Number(0.0) => Ok(base),
        value => Err(MapLoadError::InvalidWorldDefault {
            field,
            expected: base_path,
            value,
        }),
    }
}

fn order_constructors(world: &World, constructors: &mut [PendingConstructor]) {
    constructors.sort_by_key(|constructor| match constructor.kind {
        MapObjectKind::Area => {
            let position = world
                .get::<AreaCells>(constructor.entity)
                .and_then(|cells| {
                    cells
                        .0
                        .iter()
                        .min_by_key(|position| (position.z, position.y, position.x))
                })
                .copied()
                .unwrap_or(MapPosition {
                    map: u32::MAX,
                    x: u32::MAX,
                    y: u32::MAX,
                    z: u32::MAX,
                });
            (0, position.z, position.y, position.x, position.map)
        }
        MapObjectKind::Turf => {
            let position = world
                .get::<MapPosition>(constructor.entity)
                .copied()
                .expect("map turf constructor retains its position");
            // BYOND calls turf New in descending Y order within each z level.
            (
                1,
                position.z,
                u32::MAX - position.y,
                position.x,
                position.map,
            )
        }
        MapObjectKind::Object => {
            let position = world
                .get::<MapPosition>(constructor.entity)
                .copied()
                .expect("map object constructor retains its position");
            // OpenDream initializes map objects in inclusion-map order and
            // bottom-up coordinate order.
            (2, position.map, position.z, position.y, position.x)
        }
    });
}

fn resolve_procedure_indexed(
    types: &BTreeMap<u32, &rustydream_ir::TypeDefinition>,
    type_id: u32,
    name: &str,
) -> Option<u32> {
    let mut cursor = Some(type_id);
    while let Some(id) = cursor {
        let ty = types.get(&id)?;
        if let Some(procedure) = ty
            .procedures
            .get(name)
            .and_then(|procedures| procedures.last())
        {
            return Some(*procedure);
        }
        cursor = ty.parent_id;
    }
    None
}

fn resolve_initializer_indexed(
    types: &BTreeMap<u32, &rustydream_ir::TypeDefinition>,
    type_id: u32,
) -> Option<u32> {
    let mut cursor = Some(type_id);
    while let Some(id) = cursor {
        let ty = types.get(&id)?;
        if let Some(initializer) = ty.init_procedure {
            return Some(initializer);
        }
        cursor = ty.parent_id;
    }
    None
}

fn map_requirements(map: &Map) -> Result<(usize, usize), MapLoadError> {
    let mut cells = 0usize;
    let mut entities = 0usize;
    let mut areas: Vec<&MapObject> = Vec::new();
    for block in &map.blocks {
        let expected = (block.width as usize)
            .checked_mul(block.height as usize)
            .ok_or(MapLoadError::CoordinateOverflow)?;
        if expected != block.cells.len() {
            return Err(MapLoadError::InvalidBlock {
                x: block.x,
                y: block.y,
                z: block.z,
                expected,
                actual: block.cells.len(),
            });
        }
        cells = cells
            .checked_add(expected)
            .ok_or(MapLoadError::CoordinateOverflow)?;
        for key in &block.cells {
            let definition = map
                .cell_definitions
                .get(key)
                .ok_or_else(|| MapLoadError::UnknownCell(key.clone()))?;
            if let Some(area) = &definition.area {
                if !areas.iter().any(|known| *known == area) {
                    areas.push(area);
                    entities = entities
                        .checked_add(1)
                        .ok_or(MapLoadError::CoordinateOverflow)?;
                }
            }
            entities = entities
                .checked_add(usize::from(definition.turf.is_some()) + definition.objects.len())
                .ok_or(MapLoadError::CoordinateOverflow)?;
        }
    }
    Ok((cells, entities))
}

/// Change containment with immediate DM-visible consistency. All validation is
/// completed before either component is changed.
pub fn set_location(
    world: &mut World,
    entity: Entity,
    destination: Option<Entity>,
) -> Result<(), MapLoadError> {
    let old = world
        .get::<DmLocation>(entity)
        .ok_or(EcsVmError::InvalidEntity(entity))?
        .0;
    if old == destination {
        return Ok(());
    }
    if let Some(destination) = destination {
        if world.get::<DmContents>(destination).is_none() {
            return Err(MapLoadError::NotAContainer(destination));
        }
        let mut cursor = Some(destination);
        while let Some(current) = cursor {
            if current == entity {
                return Err(MapLoadError::ContainmentCycle(entity));
            }
            cursor = world
                .get::<DmLocation>(current)
                .and_then(|location| location.0);
        }
    }
    if let Some(old) = old {
        if world.get::<DmContents>(old).is_none() {
            return Err(MapLoadError::NotAContainer(old));
        }
    }
    if let Some(old) = old {
        let mut contents = world.get_mut::<DmContents>(old).unwrap();
        if let Some(index) = contents.0.iter().position(|member| *member == entity) {
            contents.0.remove(index);
        }
    }
    if let Some(destination) = destination {
        let mut contents = world.get_mut::<DmContents>(destination).unwrap();
        if !contents.0.contains(&entity) {
            contents.0.push(entity);
        }
    }
    world.get_mut::<DmLocation>(entity).unwrap().0 = destination;
    super::adjust_world_entity_reference(world, old, destination);
    super::adjust_world_entity_reference(world, old.map(|_| entity), destination.map(|_| entity));
    Ok(())
}

/// Transaction-private fast path for a freshly allocated, unpublished map
/// entity. The caller guarantees each entity is linked exactly once; unlike
/// `set_location`, this deliberately avoids quadratic duplicate scans.
fn set_initial_location_unchecked_unique(
    world: &mut World,
    entity: Entity,
    destination: Entity,
) -> Result<(), MapLoadError> {
    if entity == destination {
        return Err(MapLoadError::ContainmentCycle(entity));
    }
    let location = world
        .get::<DmLocation>(entity)
        .ok_or(EcsVmError::InvalidEntity(entity))?;
    if location.0.is_some() {
        return Err(MapLoadError::ContainmentCycle(entity));
    }
    if world.get::<DmContents>(destination).is_none() {
        return Err(MapLoadError::NotAContainer(destination));
    }
    world
        .get_mut::<DmContents>(destination)
        .unwrap()
        .0
        .push(entity);
    world.get_mut::<DmLocation>(entity).unwrap().0 = Some(destination);
    super::adjust_world_entity_reference(world, None, Some(destination));
    super::adjust_world_entity_reference(world, None, Some(entity));
    Ok(())
}

fn pending(entity: Entity, object: &MapObject, kind: MapObjectKind) -> PendingConstructor {
    PendingConstructor {
        entity,
        type_id: object.type_id,
        kind,
        initializer: None,
        new_procedure: None,
    }
}

fn constructor_rank(kind: MapObjectKind) -> u8 {
    match kind {
        MapObjectKind::Area => 0,
        MapObjectKind::Turf => 1,
        MapObjectKind::Object => 2,
    }
}

fn spawn_map_object(
    vm: &mut EcsVm,
    object: &MapObject,
    position: Option<MapPosition>,
    kind: MapObjectKind,
) -> Result<Entity, MapLoadError> {
    let entity = vm.allocate(object.type_id)?;
    let mut entity_mut = vm.world_mut().entity_mut(entity);
    match (kind, position) {
        (MapObjectKind::Area, _) => {
            entity_mut.insert((
                kind,
                DmLocation::default(),
                DmContents::default(),
                AreaCells::default(),
            ));
        }
        (_, Some(position)) => {
            entity_mut.insert((kind, DmLocation::default(), DmContents::default(), position));
        }
        (_, None) => {
            entity_mut.insert((kind, DmLocation::default(), DmContents::default()));
        }
    }
    if kind == MapObjectKind::Turf
        && let Some(position) = position
    {
        if vm
            .world()
            .resource::<TurfIndex>()
            .0
            .contains_key(&position.world_key())
        {
            vm.world_mut().despawn(entity);
            return Err(MapLoadError::DuplicateTurfCoordinate {
                x: position.x,
                y: position.y,
                z: position.z,
            });
        }
        vm.world_mut()
            .resource_mut::<TurfIndex>()
            .0
            .insert(position.world_key(), entity);
        vm.record_world_position(position);
    }
    for (name, value) in &object.variable_overrides {
        if let Err(error) = vm.store_field(entity, name, constant_value(value)) {
            if kind == MapObjectKind::Turf
                && let Some(position) = position
            {
                vm.world_mut()
                    .resource_mut::<TurfIndex>()
                    .0
                    .remove(&position.world_key());
            }
            vm.world_mut().despawn(entity);
            return Err(error.into());
        }
    }
    Ok(entity)
}

#[cfg(test)]
mod turf_lookup_tests {
    use super::*;

    #[test]
    fn turf_helpers_find_turfs_both_ways_and_ignore_other_map_objects() {
        let mut world = World::new();
        let turf = world
            .spawn((MapObjectKind::Turf, MapPosition { map: 0, x: 3, y: 2, z: 1 }))
            .id();
        let object = world
            .spawn((MapObjectKind::Object, MapPosition { map: 0, x: 3, y: 2, z: 1 }))
            .id();
        let mut index = TurfIndex::default();
        index.0.insert((3, 2, 1), turf);
        index.0.insert((5, 1, 2), world.spawn_empty().id());
        world.insert_resource(index);

        assert_eq!(turf_at(&world, 3, 2, 1), Some(turf));
        assert_eq!(turf_at(&world, 4, 2, 1), None);
        assert_eq!(turf_coordinates(&world, turf), Some((3, 2, 1)));
        assert_eq!(turf_coordinates(&world, object), None);
        assert_eq!(turf_extent(&world), Some(([5, 2, 2], 2)));
    }
}
