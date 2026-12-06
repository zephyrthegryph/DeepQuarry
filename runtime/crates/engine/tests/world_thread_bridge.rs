use bevy_ecs::entity::Entity;
use rustydream_ecs::{
    DmIdentity, DmValue, EcsVm,
    map_loader::{MapObjectKind, PendingConstructor},
};
use rustydream_engine::world_thread::{
    BridgeWork, EcsWorldThreadRuntime, WorldTaskId, WorldTaskState, WorldThreadBridge,
    WorldThreadRuntime,
};
use rustydream_ir::mir::{
    self, BasicBlock, BlockId, BytecodeSpan, ConstantValue, Instruction, OpenDreamOperand,
    Operation, Procedure, Terminator, ValueId, ValueType,
};
use rustydream_server::client_lifecycle::{ClientLifecycle, ConnectionId, LoginState};
use std::collections::BTreeMap;

#[derive(Default)]
struct Runtime {
    allocate_error: Option<String>,
    next_entity: u64,
    next_task: u64,
    calls: Vec<(WorldTaskId, u32, Option<Entity>)>,
    tasks: BTreeMap<WorldTaskId, WorldTaskState>,
    fields: Vec<(Entity, String, DmValue)>,
    deleted: Vec<Entity>,
    mob_field: Option<DmValue>,
    associated_client_mobs: Vec<(Entity, Entity)>,
}

impl Runtime {
    fn complete_last(&mut self, value: DmValue) {
        let id = self.calls.last().unwrap().0;
        self.tasks.insert(id, WorldTaskState::Complete(value));
    }
    fn fail_last(&mut self, message: &str) {
        let id = self.calls.last().unwrap().0;
        self.tasks
            .insert(id, WorldTaskState::Failed(message.into()));
    }
}

impl WorldThreadRuntime for Runtime {
    fn allocate(&mut self, _type_id: u32) -> Result<Entity, String> {
        if let Some(error) = self.allocate_error.take() {
            return Err(error);
        }
        self.next_entity += 1;
        Ok(Entity::from_bits(self.next_entity))
    }
    fn load_field(&self, _entity: Entity, name: &str) -> Result<DmValue, String> {
        if name == "mob" {
            Ok(self
                .mob_field
                .clone()
                .unwrap_or_else(|| DmValue::Entity(Entity::from_bits(999))))
        } else {
            Ok(DmValue::Null)
        }
    }
    fn store_field(&mut self, entity: Entity, name: &str, value: DmValue) -> Result<(), String> {
        self.fields.push((entity, name.into(), value));
        Ok(())
    }
    fn associate_client_mob(&mut self, client: Entity, mob: Entity) -> Result<(), String> {
        self.mob_field = Some(DmValue::Entity(mob));
        self.associated_client_mobs.push((client, mob));
        Ok(())
    }
    fn delete(&mut self, entity: Entity) -> Result<(), String> {
        self.deleted.push(entity);
        Ok(())
    }
    fn schedule(
        &mut self,
        procedure: u32,
        source: Option<Entity>,
        _arguments: Vec<DmValue>,
    ) -> Result<WorldTaskId, String> {
        self.next_task += 1;
        let id = WorldTaskId(self.next_task);
        self.calls.push((id, procedure, source));
        self.tasks.insert(id, WorldTaskState::Pending);
        Ok(id)
    }
    fn take_task_state(&mut self, task: WorldTaskId) -> Option<WorldTaskState> {
        match self.tasks.get(&task) {
            Some(WorldTaskState::Pending) | None => None,
            Some(_) => self.tasks.remove(&task),
        }
    }
}

#[test]
fn failed_client_allocation_rolls_back_lifecycle_registration() {
    let connection = ConnectionId(99);
    let mut lifecycle = ClientLifecycle::default();
    lifecycle.world_ready().unwrap();
    let effects = lifecycle.connect(connection, "broken").unwrap();
    let mut bridge = WorldThreadBridge::new(7, None, None, 20, 21);
    let mut runtime = Runtime {
        allocate_error: Some("out of entities".into()),
        ..Default::default()
    };

    let progress = bridge.apply_effects(&mut runtime, &mut lifecycle, effects);
    assert_eq!(progress.failures.len(), 1);
    assert_eq!(
        progress.failures[0].work,
        BridgeWork::CreateClient { connection }
    );
    assert!(lifecycle.session(connection).is_none());
}

#[test]
fn client_connection_assigns_engine_created_mob_after_client_new() {
    let connection = ConnectionId(101);
    let mut lifecycle = ClientLifecycle::default();
    lifecycle.world_ready().unwrap();
    let effects = lifecycle.connect(connection, "new-player").unwrap();
    let mut bridge = WorldThreadBridge::new(7, None, Some(10), 20, 21);
    bridge.set_initial_mob_entrypoints(Some(8), Some(30), Some(31));
    let mut runtime = Runtime {
        mob_field: Some(DmValue::Null),
        ..Default::default()
    };

    let progress = bridge.apply_effects(&mut runtime, &mut lifecycle, effects);
    assert!(progress.failures.is_empty());
    assert_eq!(runtime.next_entity, 2);
    assert!(runtime.associated_client_mobs.is_empty());

    bridge.pump(&mut runtime, &mut lifecycle);
    assert_eq!(runtime.calls.last().unwrap().1, 30);
    runtime.complete_last(DmValue::Null);
    bridge.pump(&mut runtime, &mut lifecycle);
    bridge.pump(&mut runtime, &mut lifecycle);
    assert_eq!(runtime.calls.last().unwrap().1, 31);
    runtime.complete_last(DmValue::Null);
    let mob_progress = bridge.pump(&mut runtime, &mut lifecycle);
    assert!(runtime.associated_client_mobs.is_empty());
    assert!(
        !mob_progress
            .completed
            .iter()
            .any(|work| matches!(work, BridgeWork::ClientMobAssociated { .. }))
    );
    bridge.pump(&mut runtime, &mut lifecycle);
    bridge.pump(&mut runtime, &mut lifecycle);
    assert_eq!(runtime.calls.last().unwrap().1, 10);
    assert!(runtime.associated_client_mobs.is_empty());

    runtime.complete_last(DmValue::Null);
    let association_progress = bridge.pump(&mut runtime, &mut lifecycle);
    assert_eq!(
        runtime.associated_client_mobs,
        [(Entity::from_bits(1), Entity::from_bits(2))]
    );
    assert!(association_progress.completed.iter().any(|work| matches!(
        work,
        BridgeWork::ClientMobAssociated { connection: id, mob, .. }
            if *id == connection && *mob == rustydream_server::client_lifecycle::RuntimeEntityId(Entity::from_bits(2).to_bits())
    )));
    assert_eq!(runtime.calls.last().unwrap().1, 20);
}

#[test]
fn constructors_run_initializer_then_new_without_publishing_early() {
    let entity = Entity::from_bits(42);
    let mut bridge = WorldThreadBridge::new(7, None, None, 20, 21);
    bridge.enqueue_constructors([PendingConstructor {
        entity,
        type_id: 9,
        kind: MapObjectKind::Turf,
        initializer: Some(10),
        new_procedure: Some(11),
    }]);
    let mut runtime = Runtime::default();
    let mut lifecycle = ClientLifecycle::default();

    assert!(
        bridge
            .pump(&mut runtime, &mut lifecycle)
            .completed
            .is_empty()
    );
    assert_eq!(runtime.calls[0], (WorldTaskId(1), 10, Some(entity)));
    runtime.complete_last(DmValue::Null);
    assert!(
        bridge
            .pump(&mut runtime, &mut lifecycle)
            .completed
            .is_empty()
    );
    assert!(
        bridge
            .pump(&mut runtime, &mut lifecycle)
            .completed
            .is_empty()
    );
    assert_eq!(runtime.calls[1], (WorldTaskId(2), 11, Some(entity)));
    runtime.complete_last(DmValue::Null);
    assert_eq!(
        bridge.pump(&mut runtime, &mut lifecycle).completed,
        [BridgeWork::Constructor { entity, type_id: 9 }]
    );
    assert!(bridge.is_idle());
}

#[test]
fn client_creation_queues_login_and_commits_only_after_fiber_completion() {
    let connection = ConnectionId(3);
    let mut lifecycle = ClientLifecycle::default();
    lifecycle.world_ready().unwrap();
    let effects = lifecycle.connect(connection, "Test User").unwrap();
    let mut bridge = WorldThreadBridge::new(7, None, None, 20, 21);
    let mut runtime = Runtime::default();
    assert!(
        bridge
            .apply_effects(&mut runtime, &mut lifecycle, effects)
            .failures
            .is_empty()
    );
    assert!(runtime.fields.iter().any(|(_, name, value)| {
        name == "ckey" && value == &DmValue::String("Test User".into())
    }));

    bridge.pump(&mut runtime, &mut lifecycle);
    let progress = bridge.pump(&mut runtime, &mut lifecycle);
    assert!(progress.completed.iter().any(
        |work| matches!(work, BridgeWork::ClientCreated { connection: id, .. } if *id == connection)
    ));
    assert_eq!(runtime.calls[0].1, 20);
    assert_eq!(
        lifecycle.session(connection).unwrap().state,
        LoginState::LoggingIn
    );

    runtime.complete_last(DmValue::Number(1.0));
    let progress = bridge.pump(&mut runtime, &mut lifecycle);
    assert_eq!(progress.completed, [BridgeWork::Login { connection }]);
    assert_eq!(
        lifecycle.session(connection).unwrap().state,
        LoginState::LoggedIn
    );
}

#[test]
fn suspended_client_new_publishes_assigned_mob_before_returning() {
    let connection = ConnectionId(31);
    let mut lifecycle = ClientLifecycle::default();
    lifecycle.world_ready().unwrap();
    let effects = lifecycle.connect(connection, "waiting-user").unwrap();
    let mut bridge = WorldThreadBridge::new(7, None, Some(10), 20, 21);
    let mut runtime = Runtime {
        mob_field: Some(DmValue::Null),
        ..Default::default()
    };
    bridge.apply_effects(&mut runtime, &mut lifecycle, effects);

    // Enter the client constructor, then leave its task pending to model a
    // sleep/input wait after DM assigned client.mob.
    bridge.pump(&mut runtime, &mut lifecycle);
    runtime.mob_field = Some(DmValue::Entity(Entity::from_bits(999)));
    let progress = bridge.pump(&mut runtime, &mut lifecycle);
    assert_eq!(runtime.calls.last().unwrap().1, 10);
    assert!(progress.completed.iter().any(|work| matches!(
        work,
        BridgeWork::ClientMobAssociated {
            connection: id,
            mob,
            ..
        } if *id == connection && *mob == rustydream_server::client_lifecycle::RuntimeEntityId(Entity::from_bits(999).to_bits())
    )));
    assert_eq!(
        lifecycle.session(connection).unwrap().mob,
        Some(rustydream_server::client_lifecycle::RuntimeEntityId(
            Entity::from_bits(999).to_bits()
        ))
    );
    assert_eq!(
        lifecycle.session(connection).unwrap().state,
        LoginState::CreatingClient
    );
    assert!(!bridge.is_idle());
}

#[test]
fn disconnect_during_client_constructor_reaps_and_deletes_without_failure() {
    let connection = ConnectionId(4);
    let mut lifecycle = ClientLifecycle::default();
    lifecycle.world_ready().unwrap();
    let effects = lifecycle.connect(connection, "impatient").unwrap();
    let mut bridge = WorldThreadBridge::new(7, None, Some(10), 20, 21);
    let mut runtime = Runtime::default();

    assert!(
        bridge
            .apply_effects(&mut runtime, &mut lifecycle, effects)
            .failures
            .is_empty()
    );
    bridge.pump(&mut runtime, &mut lifecycle);
    bridge.pump(&mut runtime, &mut lifecycle);
    assert_eq!(runtime.calls.last().unwrap().1, 10);

    let effects = lifecycle.disconnect(connection).unwrap();
    assert_eq!(
        effects,
        [
            rustydream_server::client_lifecycle::ClientLifecycleEffect::DeleteClient {
                client: rustydream_server::client_lifecycle::RuntimeEntityId(
                    Entity::from_bits(1).to_bits()
                )
            }
        ]
    );
    bridge.apply_effects(&mut runtime, &mut lifecycle, effects);
    runtime.complete_last(DmValue::Null);
    let progress = bridge.pump(&mut runtime, &mut lifecycle);

    assert!(progress.failures.is_empty());
    assert_eq!(runtime.deleted.len(), 1);
    assert!(
        progress
            .completed
            .iter()
            .any(|work| matches!(work, BridgeWork::Deleted { client: _ }))
    );
}

#[test]
fn disconnect_waits_for_logout_even_when_logout_fails() {
    let connection = ConnectionId(8);
    let mut lifecycle = ClientLifecycle::default();
    lifecycle.world_ready().unwrap();
    let effects = lifecycle.connect(connection, "tester").unwrap();
    let mut bridge = WorldThreadBridge::new(7, None, None, 20, 21);
    let mut runtime = Runtime::default();
    bridge.apply_effects(&mut runtime, &mut lifecycle, effects);
    bridge.pump(&mut runtime, &mut lifecycle);
    bridge.pump(&mut runtime, &mut lifecycle);
    runtime.complete_last(DmValue::Number(1.0));
    bridge.pump(&mut runtime, &mut lifecycle);

    let effects = lifecycle.disconnect(connection).unwrap();
    let progress = bridge.apply_effects(&mut runtime, &mut lifecycle, effects);
    assert!(progress.failures.is_empty());
    assert!(runtime.deleted.is_empty());
    assert_eq!(runtime.calls.last().unwrap().1, 21);

    runtime.fail_last("Logout crashed");
    let progress = bridge.pump(&mut runtime, &mut lifecycle);
    assert_eq!(progress.failures.len(), 1);
    assert_eq!(runtime.deleted.len(), 1);
    assert!(
        progress
            .completed
            .iter()
            .any(|work| matches!(work, BridgeWork::Deleted { .. }))
    );
}

#[test]
fn real_ecs_adapter_runs_contextual_fibers_and_pools_scheduler_storage() {
    fn procedure(id: u32, value: f32) -> Procedure {
        Procedure {
            id,
            name: format!("p{id}"),
            parameters: Vec::new(),
            argument_count: 0,
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                instructions: vec![Instruction {
                    result: Some(ValueId(0)),
                    result_type: Some(ValueType::Dynamic),
                    operation: Operation::Constant {
                        value: ConstantValue::Number(value),
                    },
                    span: BytecodeSpan { start: 0, end: 1 },
                }],
                terminator: Terminator::Return { value: ValueId(0) },
                exception: None,
            }],
        }
    }

    let module = mir::Module {
        procedures: vec![procedure(0, 1.0), procedure(1, 2.0)],
        ..Default::default()
    };
    let mut vm = EcsVm::new(module).unwrap();
    let entity = vm.world_mut().spawn(DmIdentity { type_id: 9 }).id();
    let mut bridge = WorldThreadBridge::new(7, None, None, 0, 1);
    bridge.enqueue_constructors([PendingConstructor {
        entity,
        type_id: 9,
        kind: MapObjectKind::Object,
        initializer: Some(0),
        new_procedure: Some(1),
    }]);
    let mut lifecycle = ClientLifecycle::default();
    {
        let mut runtime = EcsWorldThreadRuntime::new(&mut vm);
        assert!(
            bridge
                .pump(&mut runtime, &mut lifecycle)
                .completed
                .is_empty()
        );
        assert_eq!(
            bridge.pump(&mut runtime, &mut lifecycle).completed,
            [BridgeWork::Constructor { entity, type_id: 9 }]
        );
    }
    assert!(bridge.is_idle());
    let mut fibers = vm.world_mut().query::<&rustydream_ecs::MirFiber>();
    assert_eq!(fibers.iter(vm.world()).count(), 1);
}

#[test]
fn system_scheduled_calls_start_with_null_usr_but_explicit_usr_is_preserved() {
    let procedure = Procedure {
        id: 0,
        name: "read_usr".into(),
        parameters: vec![],
        argument_count: 0,
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![Instruction {
                result: Some(ValueId(0)),
                result_type: Some(ValueType::Dynamic),
                operation: Operation::OpenDream {
                    opcode: 0x06,
                    operands: vec![OpenDreamOperand::Reference {
                        kind: 3,
                        payload: None,
                    }],
                    inputs: vec![],
                    output_count: 1,
                },
                span: BytecodeSpan { start: 0, end: 1 },
            }],
            terminator: Terminator::Return { value: ValueId(0) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::new(mir::Module {
        procedures: vec![procedure],
        ..Default::default()
    })
    .unwrap();
    let source = vm.world_mut().spawn(DmIdentity { type_id: 9 }).id();
    let user = vm.world_mut().spawn(DmIdentity { type_id: 9 }).id();
    let mut runtime = EcsWorldThreadRuntime::new(&mut vm);

    let system = runtime.schedule(0, Some(source), vec![]).unwrap();
    runtime.advance();
    assert_eq!(
        runtime.take_task_state(system),
        Some(WorldTaskState::Complete(DmValue::Null))
    );

    let client = runtime
        .schedule_with_usr(0, Some(source), Some(user), vec![])
        .unwrap();
    runtime.advance();
    assert_eq!(
        runtime.take_task_state(client),
        Some(WorldTaskState::Complete(DmValue::Entity(user)))
    );
}
