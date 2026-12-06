use bevy_ecs::prelude::*;
use rustydream_ecs::map_loader::{
    AreaCells, DmContents, DmLocation, MapLoadError, MapLoadLimits, MapObjectKind, MapPosition,
    instantiate_map, instantiate_program_maps, set_location,
};
use rustydream_ecs::{DmIdentity, DmValue, EcsVm, EcsVmError, FiberState, GeneratedRuntime};
use rustydream_ir::mir::{
    self, BasicBlock, BlockId, BytecodeSpan, ConstantValue, Instruction, Operation,
    ParameterMetadata, Procedure, Terminator, ValueId, ValueType,
};
use rustydream_ir::{
    Constant, Map, MapBlock, MapCellDefinition, MapObject, Program, TypeDefinition,
};
use std::collections::BTreeMap;

#[derive(Component)]
struct Fields(BTreeMap<String, DmValue>);

struct Runtime;

impl GeneratedRuntime for Runtime {
    fn initialize_entity(
        &self,
        world: &mut World,
        entity: Entity,
        type_id: u32,
    ) -> Result<(), EcsVmError> {
        if !(1..=4).contains(&type_id) {
            return Err(EcsVmError::UnknownType(type_id));
        }
        world.entity_mut(entity).insert(Fields(BTreeMap::new()));
        Ok(())
    }
    fn load_field(&self, world: &World, entity: Entity, name: &str) -> Result<DmValue, EcsVmError> {
        world
            .get::<Fields>(entity)
            .and_then(|f| f.0.get(name))
            .cloned()
            .ok_or_else(|| EcsVmError::UnknownField(name.into()))
    }
    fn store_field(
        &self,
        world: &mut World,
        entity: Entity,
        name: &str,
        value: DmValue,
    ) -> Result<(), EcsVmError> {
        world
            .get_mut::<Fields>(entity)
            .ok_or(EcsVmError::InvalidEntity(entity))?
            .0
            .insert(name.into(), value);
        Ok(())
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

fn fixture_map() -> Map {
    let definition = MapCellDefinition {
        name: "a".into(),
        area: Some(MapObject {
            type_id: 1,
            variable_overrides: BTreeMap::new(),
        }),
        turf: Some(MapObject {
            type_id: 2,
            variable_overrides: BTreeMap::from([("name".into(), Constant::String("floor".into()))]),
        }),
        objects: vec![MapObject {
            type_id: 3,
            variable_overrides: BTreeMap::new(),
        }],
    };
    Map {
        max_x: 2,
        max_y: 1,
        max_z: 1,
        cell_definitions: BTreeMap::from([("a".into(), definition)]),
        blocks: vec![MapBlock {
            x: 1,
            y: 1,
            z: 1,
            width: 2,
            height: 1,
            cells: vec!["a".into(), "a".into()],
        }],
        ..Default::default()
    }
}

fn instruction(result: u32, operation: Operation) -> Instruction {
    Instruction {
        result: Some(ValueId(result)),
        result_type: Some(ValueType::Dynamic),
        operation,
        span: BytecodeSpan { start: 0, end: 1 },
    }
}

#[test]
fn block_native_returns_the_inclusive_rectangular_turf_set() {
    let procedure = Procedure {
        id: 0,
        name: "block".into(),
        argument_count: 2,
        parameters: vec![
            ParameterMetadata {
                name: "start".into(),
                default: None,
            },
            ParameterMetadata {
                name: "end".into(),
                default: None,
            },
        ],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![Instruction {
                result: Some(ValueId(0)),
                result_type: Some(ValueType::Null),
                operation: Operation::Constant {
                    value: ConstantValue::Null,
                },
                span: BytecodeSpan { start: 0, end: 0 },
            }],
            terminator: Terminator::Return { value: ValueId(0) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::with_runtime(
        mir::Module {
            procedures: vec![procedure],
            ..Default::default()
        },
        Runtime,
    )
    .unwrap();
    instantiate_map(&mut vm, 7, &fixture_map(), MapLoadLimits::default()).unwrap();
    let first = vm.locate_turf(1, 1, 1).unwrap();
    let second = vm.locate_turf(2, 1, 1).unwrap();

    let result = vm
        .invoke(0, vec![DmValue::Entity(second), DmValue::Entity(first)])
        .unwrap();

    assert!(matches!(
        result,
        DmValue::List(list)
            if list.values() == vec![DmValue::Entity(first), DmValue::Entity(second)]
    ));
}

#[test]
fn instantiates_map_objects_applies_overrides_and_reports_storage() {
    let mut vm = EcsVm::with_runtime(mir::Module::default(), Runtime).unwrap();
    let report = instantiate_map(&mut vm, 7, &fixture_map(), MapLoadLimits::default()).unwrap();
    assert_eq!(
        (report.cells, report.areas, report.turfs, report.objects),
        (2, 1, 2, 2)
    );
    assert_eq!(report.entities_created(), 5);
    assert_eq!(report.after.entities - report.before.entities, 5);
    assert!(report.after.archetypes >= report.before.archetypes);

    let mut query = vm
        .world_mut()
        .query::<(&DmIdentity, &MapPosition, &MapObjectKind, &Fields)>();
    let rows: Vec<_> = query.iter(vm.world()).collect();
    assert_eq!(rows.len(), 4);
    assert!(rows.iter().any(|(_, pos, kind, fields)| pos.map == 7
        && pos.x == 2
        && **kind == MapObjectKind::Turf
        && fields.0.get("name") == Some(&DmValue::String("floor".into()))));
    let area = report
        .constructors
        .iter()
        .find(|item| item.kind == MapObjectKind::Area)
        .unwrap()
        .entity;
    assert_eq!(vm.world().get::<AreaCells>(area).unwrap().0.len(), 2);
    assert_eq!(vm.world().get::<DmContents>(area).unwrap().0.len(), 2);
    drop(rows);
    drop(query);

    let turf_x2 = report
        .constructors
        .iter()
        .find(|item| {
            item.kind == MapObjectKind::Turf
                && vm.world().get::<MapPosition>(item.entity).unwrap().x == 2
        })
        .unwrap()
        .entity;
    let object_x1 = report
        .constructors
        .iter()
        .find(|item| {
            item.kind == MapObjectKind::Object
                && vm.world().get::<MapPosition>(item.entity).unwrap().x == 1
        })
        .unwrap()
        .entity;
    assert_eq!(vm.load_field(turf_x2, "x").unwrap(), DmValue::Number(2.0));
    assert_eq!(vm.load_field(turf_x2, "y").unwrap(), DmValue::Number(1.0));
    assert_eq!(vm.load_field(turf_x2, "z").unwrap(), DmValue::Number(1.0));
    assert_eq!(vm.load_field(object_x1, "x").unwrap(), DmValue::Number(1.0));
    set_location(vm.world_mut(), object_x1, Some(turf_x2)).unwrap();
    assert_eq!(vm.load_field(object_x1, "x").unwrap(), DmValue::Number(2.0));
}

#[test]
fn validates_limits_before_mutating_world() {
    let mut vm = EcsVm::with_runtime(mir::Module::default(), Runtime).unwrap();
    let before = vm.world().iter_entities().count();
    let error = instantiate_map(
        &mut vm,
        0,
        &fixture_map(),
        MapLoadLimits {
            max_cells: 1,
            max_entities: 10,
        },
    )
    .unwrap_err();
    assert!(matches!(error, MapLoadError::CellLimit { .. }));
    assert_eq!(vm.world().iter_entities().count(), before);
}

#[test]
fn program_loader_applies_one_aggregate_budget() {
    let mut vm = EcsVm::with_runtime(mir::Module::default(), Runtime).unwrap();
    let mut second_map = fixture_map();
    second_map.max_z = 2;
    second_map.blocks[0].z = 2;
    let program = Program {
        maps: vec![fixture_map(), second_map],
        types: vec![
            TypeDefinition {
                id: Some(1),
                path: "/area".into(),
                init_procedure: Some(40),
                procedures: BTreeMap::from([("New".into(), vec![41])]),
                ..Default::default()
            },
            TypeDefinition {
                id: Some(2),
                path: "/turf".into(),
                parent_id: Some(1),
                ..Default::default()
            },
            TypeDefinition {
                id: Some(3),
                path: "/obj".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let report = instantiate_program_maps(
        &mut vm,
        &program,
        MapLoadLimits {
            max_cells: 4,
            max_entities: 12,
        },
    )
    .unwrap();
    assert_eq!(report.maps.len(), 2);
    assert_eq!(report.cells(), 4);
    assert_eq!(report.entities_created(), 9);
    assert_eq!(report.after.entities - report.before.entities, 9);
    let turf_constructor = report.maps[0]
        .constructors
        .iter()
        .find(|item| item.type_id == 2)
        .unwrap();
    assert_eq!(turf_constructor.initializer, Some(40));
    assert_eq!(turf_constructor.new_procedure, Some(41));
    assert!(vm.locate_turf(1, 1, 1).is_some());
    assert!(vm.locate_turf(1, 1, 2).is_some());
    assert_eq!(vm.locate_turf(1, 1, 3), None);
}

#[test]
fn program_loader_materializes_defined_off_map_area_rooms() {
    let mut vm = EcsVm::with_runtime(mir::Module::default(), Runtime).unwrap();
    let program = Program {
        maps: vec![fixture_map()],
        types: vec![
            TypeDefinition {
                id: Some(1),
                path: "/area".into(),
                ..Default::default()
            },
            TypeDefinition {
                id: Some(2),
                path: "/turf".into(),
                ..Default::default()
            },
            TypeDefinition {
                id: Some(3),
                path: "/obj".into(),
                ..Default::default()
            },
            TypeDefinition {
                id: Some(4),
                path: "/area/off_map_room".into(),
                parent_id: Some(1),
                init_procedure: Some(40),
                procedures: BTreeMap::from([("New".into(), vec![41])]),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let report = instantiate_program_maps(&mut vm, &program, MapLoadLimits::default()).unwrap();
    assert_eq!(report.off_map_areas.len(), 1);
    let room = report.off_map_areas[0];
    assert_eq!(room.type_id, 4);
    assert_eq!(room.initializer, Some(40));
    assert_eq!(room.new_procedure, Some(41));
    assert!(
        vm.world()
            .get::<AreaCells>(room.entity)
            .unwrap()
            .0
            .is_empty()
    );
    assert!(
        vm.world()
            .get::<DmContents>(room.entity)
            .unwrap()
            .0
            .is_empty()
    );
    assert_eq!(report.entities_created(), 6);
}

#[test]
fn global_turf_coordinates_reject_overlapping_compiled_maps_transactionally() {
    let mut vm = EcsVm::with_runtime(mir::Module::default(), Runtime).unwrap();
    let first = instantiate_map(&mut vm, 0, &fixture_map(), MapLoadLimits::default()).unwrap();
    let original = vm.locate_turf(1, 1, 1).unwrap();
    let before = vm.world().iter_entities().count();

    let error = instantiate_map(&mut vm, 1, &fixture_map(), MapLoadLimits::default()).unwrap_err();
    assert!(matches!(
        error,
        MapLoadError::DuplicateTurfCoordinate { x: 1, y: 1, z: 1 }
    ));
    assert_eq!(vm.world().iter_entities().count(), before);
    assert_eq!(vm.locate_turf(1, 1, 1), Some(original));
    assert_eq!(first.entities_created(), 5);
}

#[test]
fn locate_coord_opcode_uses_the_global_xyz_turf_index() {
    let procedure = Procedure {
        id: 0,
        name: "locate_coord".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![
                instruction(
                    0,
                    Operation::Constant {
                        value: ConstantValue::Number(1.0),
                    },
                ),
                instruction(
                    1,
                    Operation::Constant {
                        value: ConstantValue::Number(1.0),
                    },
                ),
                instruction(
                    2,
                    Operation::Constant {
                        value: ConstantValue::Number(2.0),
                    },
                ),
                instruction(
                    3,
                    Operation::OpenDream {
                        opcode: 0x4a,
                        operands: vec![],
                        inputs: vec![ValueId(0), ValueId(1), ValueId(2)],
                        output_count: 1,
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(3) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::with_runtime(
        mir::Module {
            procedures: vec![procedure],
            ..Default::default()
        },
        Runtime,
    )
    .unwrap();
    let mut map = fixture_map();
    map.max_z = 2;
    map.blocks[0].z = 2;
    instantiate_map(&mut vm, 9, &map, MapLoadLimits::default()).unwrap();
    let expected = vm.locate_turf(1, 1, 2).unwrap();

    let fiber = vm.spawn(0).unwrap();
    vm.run_ready();
    assert_eq!(
        vm.fiber_state(fiber),
        Some(&FiberState::Complete(DmValue::Entity(expected)))
    );
}

#[test]
fn program_loader_completes_sparse_rectangular_world_with_default_turfs() {
    let mut vm = EcsVm::with_runtime(mir::Module::default(), Runtime).unwrap();
    let mut map = fixture_map();
    map.max_x = 2;
    map.max_y = 2;
    map.blocks[0].width = 1;
    map.blocks[0].cells.truncate(1);
    let program = Program {
        maps: vec![map],
        types: vec![
            TypeDefinition {
                id: Some(1),
                path: "/area".into(),
                ..Default::default()
            },
            TypeDefinition {
                id: Some(2),
                path: "/turf".into(),
                ..Default::default()
            },
            TypeDefinition {
                id: Some(3),
                path: "/world".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let report = instantiate_program_maps(&mut vm, &program, MapLoadLimits::default()).unwrap();
    assert_eq!(report.cells(), 4);
    assert_eq!(report.default_grid.as_ref().unwrap().cells, 3);
    assert_eq!(
        report
            .constructors
            .iter()
            .filter(|constructor| constructor.kind == MapObjectKind::Area)
            .count(),
        1,
        "the default area prototype is interned across explicit and filled cells"
    );
    for y in 1..=2 {
        for x in 1..=2 {
            assert!(vm.locate_turf(x, y, 1).is_some(), "missing ({x},{y},1)");
        }
    }
    let topology = vm.world_map_topology().unwrap();
    assert_eq!(topology.dimensions, [2, 2, 1]);
    assert_eq!(topology.turf_entities.len(), 4);
    assert_eq!(
        topology.turf_entities,
        vec![
            vm.locate_turf(1, 1, 1).unwrap().to_bits(),
            vm.locate_turf(2, 1, 1).unwrap().to_bits(),
            vm.locate_turf(1, 2, 1).unwrap().to_bits(),
            vm.locate_turf(2, 2, 1).unwrap().to_bits(),
        ],
        "client topology must use X-major BYOND linear order"
    );
    assert!(
        topology
            .area_entities
            .windows(2)
            .all(|pair| pair[0] == pair[1])
    );
}

#[test]
fn dmm_rows_are_projected_from_top_down_into_bottom_up_dm_coordinates() {
    let mut map = fixture_map();
    map.max_x = 1;
    map.max_y = 2;
    map.blocks[0].width = 1;
    map.blocks[0].height = 2;
    map.blocks[0].cells = vec!["top".into(), "bottom".into()];
    let mut top = map.cell_definitions["a"].clone();
    top.turf
        .as_mut()
        .unwrap()
        .variable_overrides
        .insert("name".into(), Constant::String("top".into()));
    let mut bottom = top.clone();
    bottom
        .turf
        .as_mut()
        .unwrap()
        .variable_overrides
        .insert("name".into(), Constant::String("bottom".into()));
    map.cell_definitions = BTreeMap::from([("top".into(), top), ("bottom".into(), bottom)]);
    let mut vm = EcsVm::with_runtime(mir::Module::default(), Runtime).unwrap();
    instantiate_map(&mut vm, 0, &map, MapLoadLimits::default()).unwrap();

    assert_eq!(
        vm.load_field(vm.locate_turf(1, 2, 1).unwrap(), "name")
            .unwrap(),
        DmValue::String("top".into())
    );
    assert_eq!(
        vm.load_field(vm.locate_turf(1, 1, 1).unwrap(), "name")
            .unwrap(),
        DmValue::String("bottom".into())
    );
}

#[test]
fn location_updates_are_immediate_and_cycle_failures_are_transactional() {
    let mut world = World::new();
    let parent = world
        .spawn((DmLocation::default(), DmContents::default()))
        .id();
    let child = world
        .spawn((DmLocation::default(), DmContents::default()))
        .id();
    set_location(&mut world, child, Some(parent)).unwrap();
    assert_eq!(world.get::<DmLocation>(child).unwrap().0, Some(parent));
    assert_eq!(world.get::<DmContents>(parent).unwrap().0, vec![child]);

    let error = set_location(&mut world, parent, Some(child)).unwrap_err();
    assert!(matches!(error, MapLoadError::ContainmentCycle(entity) if entity == parent));
    assert_eq!(world.get::<DmLocation>(parent).unwrap().0, None);
    assert_eq!(world.get::<DmContents>(parent).unwrap().0, vec![child]);
}
