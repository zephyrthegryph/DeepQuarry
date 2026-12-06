use bevy_ecs::entity::Entity;
use rustydream_ecs::{
    DmValue, EcsVm, EcsVmError, GeneratedRuntime,
    map_loader::{MapLoadLimits, MapObjectKind, PendingConstructor},
};
use rustydream_engine::{
    boot::{BootError, BootOrchestrator, BootPhase, BootRuntime, BootStatus},
    world_thread::{EcsWorldThreadRuntime, WorldTaskId, WorldTaskState, WorldThreadRuntime},
};
use rustydream_ir::{Program, TypeDefinition, mir};
use rustydream_server::client_lifecycle::{ClientLifecycle, ConnectionId, WorldReadiness};
use std::collections::BTreeMap;

#[derive(Default)]
struct MockRuntime {
    next_entity: u64,
    next_task: u64,
    log: Vec<String>,
    tasks: BTreeMap<WorldTaskId, WorldTaskState>,
    map_constructors: Vec<PendingConstructor>,
    fail_procedure: Option<u32>,
    deleted: Vec<Entity>,
}

impl WorldThreadRuntime for MockRuntime {
    fn allocate(&mut self, type_id: u32) -> Result<Entity, String> {
        self.next_entity += 1;
        self.log.push(format!("allocate:{type_id}"));
        Ok(Entity::from_bits(self.next_entity))
    }
    fn store_field(&mut self, _: Entity, _: &str, _: DmValue) -> Result<(), String> {
        Ok(())
    }
    fn delete(&mut self, entity: Entity) -> Result<(), String> {
        self.deleted.push(entity);
        self.log.push(format!("delete:{}", entity.to_bits()));
        Ok(())
    }
    fn schedule(
        &mut self,
        procedure: u32,
        source: Option<Entity>,
        _: Vec<DmValue>,
    ) -> Result<WorldTaskId, String> {
        self.next_task += 1;
        let task = WorldTaskId(self.next_task);
        self.log.push(format!(
            "call:{procedure}:{:?}",
            source.map(Entity::to_bits)
        ));
        self.tasks.insert(task, WorldTaskState::Pending);
        Ok(task)
    }
    fn advance(&mut self) {
        for state in self.tasks.values_mut() {
            if matches!(state, WorldTaskState::Pending) {
                *state = if self.fail_procedure.is_some_and(|id| {
                    self.log
                        .last()
                        .is_some_and(|line| line.starts_with(&format!("call:{id}:")))
                }) {
                    WorldTaskState::Failed("deliberate failure".into())
                } else {
                    WorldTaskState::Complete(DmValue::Null)
                };
            }
        }
    }
    fn take_task_state(&mut self, task: WorldTaskId) -> Option<WorldTaskState> {
        match self.tasks.get(&task) {
            Some(WorldTaskState::Pending) | None => None,
            Some(_) => self.tasks.remove(&task),
        }
    }
}

impl BootRuntime for MockRuntime {
    fn initialize_generated_globals(&mut self) -> Result<(), String> {
        self.log.push("generated-globals".into());
        Ok(())
    }
    fn load_maps(
        &mut self,
        _: &Program,
        _: MapLoadLimits,
    ) -> Result<Vec<PendingConstructor>, String> {
        self.log.push("maps".into());
        Ok(std::mem::take(&mut self.map_constructors))
    }
}

fn procedure(id: u32, name: &str) -> mir::Procedure {
    mir::Procedure {
        id,
        name: name.into(),
        parameters: Vec::new(),
        argument_count: 0,
        local_count: 0,
        entry: mir::BlockId(0),
        blocks: vec![mir::BasicBlock {
            id: mir::BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![mir::Instruction {
                result: Some(mir::ValueId(0)),
                result_type: Some(mir::ValueType::Dynamic),
                operation: mir::Operation::Constant {
                    value: mir::ConstantValue::Null,
                },
                span: mir::BytecodeSpan { start: 0, end: 0 },
            }],
            terminator: mir::Terminator::Return {
                value: mir::ValueId(0),
            },
            exception: None,
        }],
    }
}

fn fixture() -> (Program, mir::Module) {
    let mut world = TypeDefinition {
        id: Some(7),
        path: "/world".into(),
        init_procedure: Some(30),
        ..Default::default()
    };
    world.procedures.insert("New".into(), vec![31]);
    let program = Program {
        types: vec![world],
        global_init_procedure: Some(rustydream_ir::Procedure {
            id: u32::MAX,
            name: "<global_init>".into(),
            ..Default::default()
        }),
        ..Default::default()
    };
    let module = mir::Module {
        procedures: vec![
            procedure(u32::MAX, "<global_init>"),
            procedure(10, "init"),
            procedure(11, "New"),
            procedure(30, "world-init"),
            procedure(31, "world/New"),
        ],
        type_count: 8,
        ..Default::default()
    };
    (program, module)
}

fn drive(
    boot: &mut BootOrchestrator<'_>,
    runtime: &mut impl BootRuntime,
    lifecycle: &mut ClientLifecycle,
) -> BootStatus {
    for _ in 0..40 {
        let status = boot.pump(runtime, lifecycle);
        if !matches!(status, BootStatus::Starting(_)) {
            return status;
        }
    }
    panic!("boot did not terminate")
}

#[test]
fn boot_orders_all_phases_and_publishes_waiting_clients_last() {
    let (program, module) = fixture();
    let map_entity = Entity::from_bits(99);
    let mut runtime = MockRuntime {
        map_constructors: vec![PendingConstructor {
            entity: map_entity,
            type_id: 4,
            kind: MapObjectKind::Turf,
            initializer: Some(10),
            new_procedure: Some(11),
        }],
        ..Default::default()
    };
    let mut lifecycle = ClientLifecycle::default();
    lifecycle.connect(ConnectionId(5), "tester").unwrap();
    let mut boot = BootOrchestrator::new(&program, &module, MapLoadLimits::default()).unwrap();

    let status = drive(&mut boot, &mut runtime, &mut lifecycle);
    let BootStatus::Ready { client_effects } = status else {
        panic!("expected ready")
    };
    assert_eq!(client_effects.len(), 1);
    assert_eq!(lifecycle.readiness(), WorldReadiness::Ready);
    assert_eq!(
        runtime.log,
        vec![
            "generated-globals",
            "allocate:7",
            "call:30:Some(1)",
            "call:4294967295:None",
            "maps",
            "call:10:Some(99)",
            "call:11:Some(99)",
            "call:31:Some(1)",
        ]
    );
}

#[test]
fn constructor_failure_is_structured_rolls_back_and_never_publishes() {
    let (program, module) = fixture();
    let entity = Entity::from_bits(88);
    let mut runtime = MockRuntime {
        fail_procedure: Some(10),
        map_constructors: vec![PendingConstructor {
            entity,
            type_id: 4,
            kind: MapObjectKind::Object,
            initializer: Some(10),
            new_procedure: None,
        }],
        ..Default::default()
    };
    let mut lifecycle = ClientLifecycle::default();
    lifecycle.connect(ConnectionId(1), "waiting").unwrap();
    let mut boot = BootOrchestrator::new(&program, &module, MapLoadLimits::default()).unwrap();
    let BootStatus::Failed(BootError::Runtime {
        phase,
        procedure,
        entity: failed_entity,
        ..
    }) = drive(&mut boot, &mut runtime, &mut lifecycle)
    else {
        panic!("expected failure")
    };
    assert_eq!(phase, BootPhase::Constructors);
    assert_eq!(procedure, Some(10));
    assert_eq!(failed_entity, Some(entity));
    assert_eq!(runtime.deleted, [Entity::from_bits(1), entity]);
    assert_eq!(lifecycle.readiness(), WorldReadiness::Starting);
}

#[test]
fn entrypoints_must_exist_in_verified_mir() {
    let (program, mut module) = fixture();
    module.procedures.retain(|procedure| procedure.id != 31);
    let error = BootOrchestrator::new(&program, &module, MapLoadLimits::default())
        .err()
        .expect("missing /world/New must reject boot metadata");
    assert!(
        matches!(error, BootError::Metadata(message) if message.contains("/world/New") && message.contains("31"))
    );
}

struct Layout;
impl GeneratedRuntime for Layout {
    fn initialize_entity(
        &self,
        _: &mut bevy_ecs::world::World,
        _: Entity,
        type_id: u32,
    ) -> Result<(), EcsVmError> {
        (type_id == 7)
            .then_some(())
            .ok_or(EcsVmError::UnknownType(type_id))
    }
    fn load_field(
        &self,
        _: &bevy_ecs::world::World,
        _: Entity,
        name: &str,
    ) -> Result<DmValue, EcsVmError> {
        Err(EcsVmError::UnknownField(name.into()))
    }
    fn store_field(
        &self,
        _: &mut bevy_ecs::world::World,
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
        _: &mut bevy_ecs::world::World,
        _: Entity,
        from: u32,
        to: u32,
    ) -> Result<(), EcsVmError> {
        (from == to)
            .then_some(())
            .ok_or(EcsVmError::UnknownType(to))
    }
}

#[test]
fn real_ecs_runtime_executes_resumable_boot_entrypoints() {
    let (mut program, module) = fixture();
    program.maps.clear();
    let mut vm = EcsVm::with_runtime(module.clone(), Layout).unwrap();
    let mut runtime = EcsWorldThreadRuntime::new(&mut vm);
    let mut lifecycle = ClientLifecycle::default();
    let mut boot = BootOrchestrator::new(&program, &module, MapLoadLimits::default()).unwrap();
    assert!(matches!(
        drive(&mut boot, &mut runtime, &mut lifecycle),
        BootStatus::Ready { .. }
    ));
    assert_eq!(lifecycle.readiness(), WorldReadiness::Ready);
    assert_eq!(
        runtime
            .vm()
            .world()
            .iter_entities()
            .filter(|entity| entity.contains::<rustydream_ecs::DmIdentity>())
            .count(),
        1
    );
}
