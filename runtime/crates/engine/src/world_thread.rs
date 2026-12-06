//! World-thread ownership of deferred DM construction and client lifecycle work.
//!
//! Network code only produces `ClientLifecycleEffect`s. This bridge serializes
//! those effects with map constructors and feeds completed calls back into the
//! lifecycle state machine. The executor contract is deliberately asynchronous:
//! a call may suspend across any number of ticks.

use bevy_ecs::entity::Entity;
use rustydream_ecs::{
    AtomAppearanceSnapshot, DmOutputEvent, DmUiEvent, DmValue, DmVerbInfo, EcsVm, FiberState,
    map_loader::PendingConstructor,
};
use rustydream_server::client_lifecycle::{
    ClientLifecycle, ClientLifecycleEffect, ClientLifecycleError, ConnectionId, RuntimeEntityId,
};
use std::collections::{BTreeMap, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WorldTaskId(pub u64);

#[derive(Clone, Debug, PartialEq)]
pub enum WorldTaskState {
    Pending,
    Complete(DmValue),
    Failed(String),
}

/// Operations that must execute exclusively on the owning ECS world thread.
pub trait WorldThreadRuntime {
    fn allocate(&mut self, type_id: u32) -> Result<Entity, String>;
    fn load_field(&self, _entity: Entity, _name: &str) -> Result<DmValue, String> {
        Ok(DmValue::Null)
    }
    fn store_field(&mut self, entity: Entity, name: &str, value: DmValue) -> Result<(), String>;
    fn associate_client_mob(&mut self, _client: Entity, _mob: Entity) -> Result<(), String> {
        Ok(())
    }
    fn delete(&mut self, entity: Entity) -> Result<(), String>;
    /// Delete lifecycle-owned storage if it is still live. DM's built-in
    /// Logout is permitted to delete `/client` before the network bridge's
    /// final cleanup effect is reaped.
    fn delete_if_live(&mut self, entity: Entity) -> Result<(), String> {
        self.delete(entity)
    }
    fn schedule(
        &mut self,
        procedure: u32,
        source: Option<Entity>,
        arguments: Vec<DmValue>,
    ) -> Result<WorldTaskId, String>;
    fn schedule_with_usr(
        &mut self,
        procedure: u32,
        source: Option<Entity>,
        usr: Option<Entity>,
        arguments: Vec<DmValue>,
    ) -> Result<WorldTaskId, String> {
        let _ = usr;
        self.schedule(procedure, source, arguments)
    }
    fn advance(&mut self) {}
    fn take_task_state(&mut self, task: WorldTaskId) -> Option<WorldTaskState>;
    fn drain_output_events(&mut self) -> Vec<DmOutputEvent> {
        Vec::new()
    }
    fn drain_ui_events(&mut self) -> Vec<DmUiEvent> {
        Vec::new()
    }
    fn drain_background_failures(&mut self) -> Vec<String> {
        Vec::new()
    }
    fn drain_runtime_errors(&mut self) -> Vec<String> {
        Vec::new()
    }
    fn atom_appearance_snapshot(&self, _entity: Entity) -> Result<AtomAppearanceSnapshot, String> {
        Err("runtime does not expose atom appearances".into())
    }
    fn is_world_entity(&self, _entity: Entity) -> bool {
        false
    }
    fn display_value(&self, value: &DmValue) -> String {
        format!("{value:?}")
    }
    fn entity_verbs(&self, _entity: Entity) -> Result<Vec<DmVerbInfo>, String> {
        Ok(Vec::new())
    }
    fn step_from(&self, _entity: Entity, _direction: i32) -> Result<DmValue, String> {
        Ok(DmValue::Null)
    }
    fn resume_prompt(&mut self, _prompt_id: u32, _value: DmValue) -> Result<(), String> {
        Err("runtime does not support prompt resumption".into())
    }
}

/// Real adapter for the Bevy-backed MIR scheduler.
pub struct EcsWorldThreadRuntime<'a> {
    vm: &'a mut EcsVm,
    next_task: u64,
    tasks: BTreeMap<WorldTaskId, Entity>,
    reusable_fibers: Vec<Entity>,
}

impl<'a> EcsWorldThreadRuntime<'a> {
    pub fn new(vm: &'a mut EcsVm) -> Self {
        Self {
            vm,
            next_task: 0,
            tasks: BTreeMap::new(),
            reusable_fibers: Vec::new(),
        }
    }

    pub fn vm(&self) -> &EcsVm {
        self.vm
    }

    pub fn vm_mut(&mut self) -> &mut EcsVm {
        self.vm
    }
}

impl WorldThreadRuntime for EcsWorldThreadRuntime<'_> {
    fn allocate(&mut self, type_id: u32) -> Result<Entity, String> {
        self.vm.allocate(type_id).map_err(|error| error.to_string())
    }
    fn load_field(&self, entity: Entity, name: &str) -> Result<DmValue, String> {
        self.vm
            .load_field(entity, name)
            .map_err(|error| error.to_string())
    }
    fn store_field(&mut self, entity: Entity, name: &str, value: DmValue) -> Result<(), String> {
        self.vm
            .store_field(entity, name, value)
            .map_err(|error| error.to_string())
    }
    fn associate_client_mob(&mut self, client: Entity, mob: Entity) -> Result<(), String> {
        self.vm
            .associate_client_mob(client, mob)
            .map_err(|error| error.to_string())
    }
    fn delete(&mut self, entity: Entity) -> Result<(), String> {
        self.vm.delete(entity).map_err(|error| error.to_string())
    }
    fn delete_if_live(&mut self, entity: Entity) -> Result<(), String> {
        if self.vm.world().get_entity(entity).is_ok() {
            self.delete(entity)
        } else {
            Ok(())
        }
    }
    fn schedule(
        &mut self,
        procedure: u32,
        source: Option<Entity>,
        arguments: Vec<DmValue>,
    ) -> Result<WorldTaskId, String> {
        let fiber = if let Some(fiber) = self.reusable_fibers.pop() {
            self.vm
                .reset_reusable_fiber_with_execution_context(
                    fiber, procedure, arguments, source, None,
                )
                .map_err(|error| error.to_string())?;
            fiber
        } else {
            self.vm
                .spawn_reusable_with_execution_context(procedure, arguments, source, None)
                .map_err(|error| error.to_string())?
        };
        self.next_task = self
            .next_task
            .checked_add(1)
            .ok_or("world task id exhausted")?;
        let task = WorldTaskId(self.next_task);
        self.tasks.insert(task, fiber);
        Ok(task)
    }
    fn schedule_with_usr(
        &mut self,
        procedure: u32,
        source: Option<Entity>,
        usr: Option<Entity>,
        arguments: Vec<DmValue>,
    ) -> Result<WorldTaskId, String> {
        let fiber = if let Some(fiber) = self.reusable_fibers.pop() {
            self.vm
                .reset_reusable_fiber_with_execution_context(
                    fiber, procedure, arguments, source, usr,
                )
                .map_err(|error| error.to_string())?;
            fiber
        } else {
            self.vm
                .spawn_reusable_with_execution_context(procedure, arguments, source, usr)
                .map_err(|error| error.to_string())?
        };
        self.next_task = self
            .next_task
            .checked_add(1)
            .ok_or("world task id exhausted")?;
        let task = WorldTaskId(self.next_task);
        self.tasks.insert(task, fiber);
        Ok(task)
    }
    fn drain_output_events(&mut self) -> Vec<DmOutputEvent> {
        self.vm.drain_output_events()
    }
    fn drain_ui_events(&mut self) -> Vec<DmUiEvent> {
        self.vm.drain_ui_events()
    }
    fn drain_background_failures(&mut self) -> Vec<String> {
        self.vm.drain_background_failures()
    }
    fn drain_runtime_errors(&mut self) -> Vec<String> {
        self.vm.drain_runtime_errors()
    }
    fn atom_appearance_snapshot(&self, entity: Entity) -> Result<AtomAppearanceSnapshot, String> {
        self.vm
            .atom_appearance_snapshot(entity)
            .map_err(|error| error.to_string())
    }
    fn is_world_entity(&self, entity: Entity) -> bool {
        self.vm.world_entity() == Some(entity)
    }
    fn display_value(&self, value: &DmValue) -> String {
        self.vm.display_value(value)
    }
    fn entity_verbs(&self, entity: Entity) -> Result<Vec<DmVerbInfo>, String> {
        self.vm
            .entity_verbs(entity)
            .map_err(|error| error.to_string())
    }
    fn step_from(&self, entity: Entity, direction: i32) -> Result<DmValue, String> {
        self.vm
            .step_from(entity, direction)
            .map_err(|error| error.to_string())
    }
    fn resume_prompt(&mut self, prompt_id: u32, value: DmValue) -> Result<(), String> {
        self.vm
            .resume_prompt(prompt_id, value)
            .map_err(|error| error.to_string())
    }
    fn advance(&mut self) {
        self.vm.run_scheduler_slice();
    }
    fn take_task_state(&mut self, task: WorldTaskId) -> Option<WorldTaskState> {
        let fiber = *self.tasks.get(&task)?;
        let state = self.vm.take_finished_reusable_fiber(fiber)?;
        self.tasks.remove(&task);
        self.reusable_fibers.push(fiber);
        Some(match state {
            FiberState::Ready | FiberState::WaitingForInput(_) => {
                unreachable!("only terminal fibers are reaped")
            }
            FiberState::Complete(value) => WorldTaskState::Complete(value),
            FiberState::Failed(error) => WorldTaskState::Failed(error.to_string()),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BridgeWork {
    CreateClient {
        connection: ConnectionId,
    },
    Constructor {
        entity: Entity,
        type_id: u32,
    },
    ClientCreated {
        connection: ConnectionId,
        client: RuntimeEntityId,
    },
    /// DM assigned `client.mob` while `/client/New()` was still running. DM
    /// constructors may sleep or wait for input after making the client
    /// playable, so client-visible state must not wait for the constructor's
    /// eventual return.
    ClientMobAssociated {
        connection: ConnectionId,
        client: RuntimeEntityId,
        mob: RuntimeEntityId,
    },
    Login {
        connection: ConnectionId,
    },
    Logout {
        connection: ConnectionId,
    },
    Deleted {
        client: RuntimeEntityId,
    },
    Invocation {
        connection: ConnectionId,
        procedure: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BridgeFailure {
    pub work: BridgeWork,
    pub message: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BridgeProgress {
    pub completed: Vec<BridgeWork>,
    pub failures: Vec<BridgeFailure>,
}

#[derive(Clone, Debug)]
struct ConstructorWork {
    constructor: PendingConstructor,
    next: ConstructorStage,
    client: Option<(ConnectionId, RuntimeEntityId)>,
    client_mob: Option<(ConnectionId, RuntimeEntityId, RuntimeEntityId)>,
}

#[derive(Clone, Copy, Debug)]
enum ConstructorStage {
    Initializer,
    New,
}

#[derive(Clone, Debug)]
enum PendingCall {
    Constructor(ConstructorWork),
    Login {
        connection: ConnectionId,
    },
    Logout {
        connection: ConnectionId,
        client: RuntimeEntityId,
        delete_after: bool,
    },
    Invocation {
        connection: ConnectionId,
        procedure: u32,
    },
}

/// Serial bridge between server effects and the DM scheduler.
pub struct WorldThreadBridge {
    client_type: u32,
    initial_mob_type: Option<u32>,
    initial_mob_initializer: Option<u32>,
    initial_mob_new: Option<u32>,
    client_initializer: Option<u32>,
    client_new: Option<u32>,
    login_procedure: Option<u32>,
    logout_procedure: Option<u32>,
    constructors: VecDeque<ConstructorWork>,
    calls: BTreeMap<WorldTaskId, PendingCall>,
    client_builtins: BTreeMap<ConnectionId, ClientBuiltins>,
}

#[derive(Clone, Debug)]
pub struct ClientBuiltins {
    pub key: String,
    pub address: String,
    pub version: u16,
    pub build: u16,
}

impl WorldThreadBridge {
    pub fn new(
        client_type: u32,
        client_initializer: Option<u32>,
        client_new: Option<u32>,
        login_procedure: u32,
        logout_procedure: u32,
    ) -> Self {
        Self::with_optional_lifecycle(
            client_type,
            client_initializer,
            client_new,
            Some(login_procedure),
            Some(logout_procedure),
        )
    }

    /// Construct a bridge when the account/mob boundary is not yet available.
    /// Client allocation and `/client` construction remain real; optional
    /// Login/Logout calls are only scheduled when their source semantics have
    /// been resolved by the caller.
    pub fn with_optional_lifecycle(
        client_type: u32,
        client_initializer: Option<u32>,
        client_new: Option<u32>,
        login_procedure: Option<u32>,
        logout_procedure: Option<u32>,
    ) -> Self {
        Self {
            client_type,
            initial_mob_type: None,
            initial_mob_initializer: None,
            initial_mob_new: None,
            client_initializer,
            client_new,
            login_procedure,
            logout_procedure,
            constructors: VecDeque::new(),
            calls: BTreeMap::new(),
            client_builtins: BTreeMap::new(),
        }
    }

    pub fn set_initial_mob_type(&mut self, initial_mob_type: Option<u32>) {
        self.initial_mob_type = initial_mob_type;
    }

    pub fn set_initial_mob_entrypoints(
        &mut self,
        initial_mob_type: Option<u32>,
        initializer: Option<u32>,
        new_procedure: Option<u32>,
    ) {
        self.initial_mob_type = initial_mob_type;
        self.initial_mob_initializer = initializer;
        self.initial_mob_new = new_procedure;
    }

    pub fn set_client_builtins(&mut self, connection: ConnectionId, builtins: ClientBuiltins) {
        self.client_builtins.insert(connection, builtins);
    }

    pub fn enqueue_constructors(
        &mut self,
        constructors: impl IntoIterator<Item = PendingConstructor>,
    ) {
        self.constructors
            .extend(constructors.into_iter().map(|constructor| ConstructorWork {
                constructor,
                next: ConstructorStage::Initializer,
                client: None,
                client_mob: None,
            }));
    }

    pub fn invoke(
        &mut self,
        runtime: &mut impl WorldThreadRuntime,
        connection: ConnectionId,
        procedure: u32,
        source: Entity,
        arguments: Vec<DmValue>,
    ) -> BridgeProgress {
        let mut progress = BridgeProgress::default();
        self.schedule_call(
            runtime,
            procedure,
            Some(source),
            arguments,
            PendingCall::Invocation {
                connection,
                procedure,
            },
            &mut progress,
        );
        progress
    }

    pub fn invoke_with_usr(
        &mut self,
        runtime: &mut impl WorldThreadRuntime,
        connection: ConnectionId,
        procedure: u32,
        source: Entity,
        usr: Entity,
        arguments: Vec<DmValue>,
    ) -> BridgeProgress {
        let mut progress = BridgeProgress::default();
        let call = PendingCall::Invocation {
            connection,
            procedure,
        };
        match runtime.schedule_with_usr(procedure, Some(source), Some(usr), arguments) {
            Ok(task) => {
                self.calls.insert(task, call);
            }
            Err(message) => progress.failures.push(BridgeFailure {
                work: call.work(),
                message,
            }),
        }
        progress
    }

    pub fn is_idle(&self) -> bool {
        self.constructors.is_empty() && self.calls.is_empty()
    }

    /// Cancel client constructors that have not entered the MIR scheduler.
    /// Calls already running remain owned by `calls` and are reaped normally;
    /// their completion path deletes the entity if shutdown removed the
    /// lifecycle session in the meantime.
    pub fn cancel_queued_clients(
        &mut self,
        runtime: &mut impl WorldThreadRuntime,
    ) -> BridgeProgress {
        let progress = BridgeProgress::default();
        let mut retained = VecDeque::new();
        while let Some(work) = self.constructors.pop_front() {
            if work.client.is_some() {
                // Lifecycle disconnect/shutdown now publishes `/client` at
                // allocation time and therefore always emits DeleteClient.
                // Dropping queued constructor work must not delete it twice.
            } else if let Some((_, _, mob)) = work.client_mob {
                let _ = runtime.delete_if_live(entity_id(mob));
            } else {
                retained.push_back(work);
            }
        }
        self.constructors = retained;
        progress
    }

    pub fn apply_effects(
        &mut self,
        runtime: &mut impl WorldThreadRuntime,
        lifecycle: &mut ClientLifecycle,
        effects: impl IntoIterator<Item = ClientLifecycleEffect>,
    ) -> BridgeProgress {
        let mut progress = BridgeProgress::default();
        for effect in effects {
            match effect {
                ClientLifecycleEffect::CreateClient { connection, ckey } => {
                    let allocation = runtime.allocate(self.client_type).and_then(|entity| {
                        let builtins = self.client_builtins.get(&connection);
                        let fields = [
                            (
                                "key",
                                DmValue::String(
                                    builtins
                                        .map_or_else(|| ckey.clone(), |value| value.key.clone()),
                                ),
                            ),
                            ("ckey", DmValue::String(ckey)),
                            ("connection", DmValue::String("seeker".into())),
                            (
                                "address",
                                builtins.map_or(DmValue::Null, |value| {
                                    DmValue::String(value.address.clone())
                                }),
                            ),
                            (
                                "byond_version",
                                DmValue::Number(builtins.map_or(516, |value| value.version) as f64),
                            ),
                            (
                                "byond_build",
                                DmValue::Number(builtins.map_or(1687, |value| value.build) as f64),
                            ),
                        ];
                        for (name, value) in fields {
                            if let Err(error) = runtime.store_field(entity, name, value) {
                                let _ = runtime.delete(entity);
                                return Err(error);
                            }
                        }
                        let mut allocated_mob = None;
                        if let Some(mob_type) = self.initial_mob_type {
                            let mob = runtime.allocate(mob_type).inspect_err(|_| {
                                let _ = runtime.delete(entity);
                            })?;
                            allocated_mob = Some((mob_type, mob));
                        }
                        Ok((entity, allocated_mob))
                    });
                    match allocation {
                        Ok((entity, allocated_mob)) => {
                            let client_id = runtime_id(entity);
                            if let Err(error) = lifecycle.client_allocated(connection, client_id) {
                                if let Some((_, mob)) = allocated_mob {
                                    let _ = runtime.delete_if_live(mob);
                                }
                                let _ = runtime.delete_if_live(entity);
                                let _ = lifecycle.client_creation_failed(connection);
                                progress.failures.push(lifecycle_failure(
                                    BridgeWork::CreateClient { connection },
                                    error,
                                ));
                                continue;
                            }
                            if let Some((mob_type, mob)) = allocated_mob {
                                self.constructors.push_back(ConstructorWork {
                                    constructor: PendingConstructor {
                                        entity: mob,
                                        type_id: mob_type,
                                        kind: rustydream_ecs::map_loader::MapObjectKind::Object,
                                        initializer: self.initial_mob_initializer,
                                        new_procedure: self.initial_mob_new,
                                    },
                                    next: ConstructorStage::Initializer,
                                    client: None,
                                    client_mob: None,
                                });
                            }
                            self.constructors.push_back(ConstructorWork {
                                constructor: PendingConstructor {
                                    entity,
                                    type_id: self.client_type,
                                    kind: rustydream_ecs::map_loader::MapObjectKind::Object,
                                    initializer: self.client_initializer,
                                    new_procedure: self.client_new,
                                },
                                next: ConstructorStage::Initializer,
                                client: Some((connection, client_id)),
                                // Keep the engine-created initial mob detached
                                // while DM executes /client/New(). BYOND assigns
                                // the initial mob from its built-in parent New,
                                // not before the user-defined override begins.
                                // We currently emulate that boundary when the
                                // override completes; DM assignments made by
                                // the override itself are still detected and
                                // published early by publish_pending_client_mobs.
                                client_mob: allocated_mob
                                    .map(|(_, mob)| (connection, client_id, runtime_id(mob))),
                            });
                        }
                        Err(message) => {
                            let _ = lifecycle.client_creation_failed(connection);
                            progress.failures.push(BridgeFailure {
                                work: BridgeWork::CreateClient { connection },
                                message,
                            });
                        }
                    }
                }
                ClientLifecycleEffect::InvokeLogin { connection, client } => {
                    if let Some(procedure) = self.login_procedure {
                        let source = lifecycle
                            .session(connection)
                            .and_then(|session| session.mob)
                            .unwrap_or(client);
                        self.schedule_call(
                            runtime,
                            procedure,
                            Some(entity_id(source)),
                            Vec::new(),
                            PendingCall::Login { connection },
                            &mut progress,
                        );
                    } else {
                        let _ = lifecycle.finish_login(connection, false);
                        progress.failures.push(BridgeFailure {
                            work: BridgeWork::Login { connection },
                            message: "Login source/procedure is not configured".into(),
                        });
                    }
                }
                ClientLifecycleEffect::InvokeLogout {
                    connection,
                    client,
                    mob,
                } => {
                    if let Some(procedure) = self.logout_procedure {
                        let source = mob.unwrap_or(client);
                        self.schedule_call(
                            runtime,
                            procedure,
                            Some(entity_id(source)),
                            Vec::new(),
                            PendingCall::Logout {
                                connection,
                                client,
                                delete_after: false,
                            },
                            &mut progress,
                        );
                    } else {
                        progress.completed.push(BridgeWork::Logout { connection });
                    }
                }
                ClientLifecycleEffect::DeleteClient { client } => {
                    let constructor_active = self.calls.values().any(|call| {
                        matches!(call, PendingCall::Constructor(work)
                            if work.client.is_some_and(|(_, queued)| queued == client)
                                || work.client_mob.is_some_and(|(_, queued, _)| queued == client))
                    });
                    let mut retained = VecDeque::new();
                    while let Some(work) = self.constructors.pop_front() {
                        let belongs_to_client =
                            work.client.is_some_and(|(_, queued)| queued == client)
                                || work
                                    .client_mob
                                    .is_some_and(|(_, queued, _)| queued == client);
                        if belongs_to_client {
                            if let Some((_, _, mob)) = work.client_mob {
                                let _ = runtime.delete_if_live(entity_id(mob));
                            }
                        } else {
                            retained.push_back(work);
                        }
                    }
                    self.constructors = retained;
                    if constructor_active {
                        // Deleting the source immediately makes the active
                        // constructor return on its next scheduler boundary.
                        // Its orphan completion path performs the one delete.
                    } else if let Some(PendingCall::Logout { delete_after, .. }) = self.calls.values_mut().find(|call| matches!(call, PendingCall::Logout { client: pending, .. } if *pending == client)) {
                        *delete_after = true;
                    } else {
                        self.delete_client(runtime, client, &mut progress);
                    }
                }
            }
        }
        progress
    }

    /// Schedule new work and harvest finished fibers. Call once per world tick.
    pub fn pump(
        &mut self,
        runtime: &mut impl WorldThreadRuntime,
        lifecycle: &mut ClientLifecycle,
    ) -> BridgeProgress {
        let mut progress = BridgeProgress::default();
        if self.calls.is_empty() {
            if let Some(work) = self.constructors.pop_front() {
                self.schedule_constructor(runtime, lifecycle, work, &mut progress);
            }
        }

        runtime.advance();

        self.publish_pending_client_mobs(runtime, lifecycle, &mut progress);

        let finished: Vec<_> = self
            .calls
            .iter()
            .filter_map(|(id, _)| match runtime.take_task_state(*id) {
                Some(WorldTaskState::Complete(value)) => Some((*id, Ok(value))),
                Some(WorldTaskState::Failed(error)) => Some((*id, Err(error))),
                Some(WorldTaskState::Pending) | None => None,
            })
            .collect();
        for (id, result) in finished {
            let call = self.calls.remove(&id).expect("finished task is registered");
            self.finish_call(runtime, lifecycle, call, result, &mut progress);
        }
        progress
    }

    fn publish_pending_client_mobs(
        &self,
        runtime: &mut impl WorldThreadRuntime,
        lifecycle: &mut ClientLifecycle,
        progress: &mut BridgeProgress,
    ) {
        let pending = self
            .calls
            .values()
            .filter_map(|call| match call {
                PendingCall::Constructor(ConstructorWork {
                    client: Some(client),
                    ..
                }) => Some(*client),
                _ => None,
            })
            .chain(self.constructors.iter().filter_map(|work| work.client))
            .collect::<Vec<_>>();

        for (connection, client) in pending {
            if lifecycle
                .session(connection)
                .is_none_or(|session| session.mob.is_some())
            {
                continue;
            }
            let mob = match runtime.load_field(entity_id(client), "mob") {
                Ok(DmValue::Entity(mob)) => mob,
                Ok(DmValue::Null) => continue,
                Ok(value) => {
                    progress.failures.push(BridgeFailure {
                        work: BridgeWork::ClientCreated { connection, client },
                        message: format!("client.mob is not an entity: {value:?}"),
                    });
                    continue;
                }
                Err(message) => {
                    progress.failures.push(BridgeFailure {
                        work: BridgeWork::ClientCreated { connection, client },
                        message: format!("cannot read client.mob: {message}"),
                    });
                    continue;
                }
            };
            let mob_id = runtime_id(mob);
            if let Err(error) = lifecycle.associate_mob(connection, Some(mob_id)) {
                progress.failures.push(lifecycle_failure(
                    BridgeWork::ClientCreated { connection, client },
                    error,
                ));
                continue;
            }
            if let Err(message) = runtime.associate_client_mob(entity_id(client), mob) {
                let _ = lifecycle.associate_mob(connection, None);
                progress.failures.push(BridgeFailure {
                    work: BridgeWork::ClientCreated { connection, client },
                    message: format!("cannot associate client and mob: {message}"),
                });
                continue;
            }
            progress.completed.push(BridgeWork::ClientMobAssociated {
                connection,
                client,
                mob: mob_id,
            });
        }
    }

    fn schedule_constructor(
        &mut self,
        runtime: &mut impl WorldThreadRuntime,
        lifecycle: &mut ClientLifecycle,
        mut work: ConstructorWork,
        progress: &mut BridgeProgress,
    ) {
        let procedure = match work.next {
            ConstructorStage::Initializer => work.constructor.initializer,
            ConstructorStage::New => work.constructor.new_procedure,
        };
        if let Some(procedure) = procedure {
            match runtime.schedule(procedure, Some(work.constructor.entity), Vec::new()) {
                Ok(task) => {
                    self.calls.insert(task, PendingCall::Constructor(work));
                }
                Err(message) => {
                    self.constructor_failed(runtime, lifecycle, work, message, progress)
                }
            }
        } else if matches!(work.next, ConstructorStage::Initializer) {
            work.next = ConstructorStage::New;
            self.constructors.push_front(work);
        } else {
            self.finish_constructor(runtime, lifecycle, work, None, progress);
        }
    }

    fn finish_call(
        &mut self,
        runtime: &mut impl WorldThreadRuntime,
        lifecycle: &mut ClientLifecycle,
        call: PendingCall,
        result: Result<DmValue, String>,
        progress: &mut BridgeProgress,
    ) {
        match (call, result) {
            (PendingCall::Constructor(mut work), Ok(_))
                if matches!(work.next, ConstructorStage::Initializer) =>
            {
                work.next = ConstructorStage::New;
                self.constructors.push_front(work);
            }
            (PendingCall::Constructor(work), Ok(value)) => {
                self.finish_constructor(runtime, lifecycle, work, Some(value), progress)
            }
            (PendingCall::Constructor(work), Err(message)) => {
                self.constructor_failed(runtime, lifecycle, work, message, progress)
            }
            (PendingCall::Login { connection }, Ok(value)) => {
                let accepted = value.truthy();
                match lifecycle.finish_login(connection, accepted) {
                    Ok(()) => progress.completed.push(BridgeWork::Login { connection }),
                    Err(error) => progress
                        .failures
                        .push(lifecycle_failure(BridgeWork::Login { connection }, error)),
                }
            }
            (PendingCall::Login { connection }, Err(message)) => {
                let _ = lifecycle.finish_login(connection, false);
                progress.failures.push(BridgeFailure {
                    work: BridgeWork::Login { connection },
                    message,
                });
            }
            (
                PendingCall::Logout {
                    connection,
                    client,
                    delete_after,
                },
                result,
            ) => {
                match result {
                    Ok(_) => progress.completed.push(BridgeWork::Logout { connection }),
                    Err(message) => progress.failures.push(BridgeFailure {
                        work: BridgeWork::Logout { connection },
                        message,
                    }),
                }
                if delete_after {
                    self.delete_client(runtime, client, progress);
                }
            }
            (
                PendingCall::Invocation {
                    connection,
                    procedure,
                },
                result,
            ) => match result {
                Ok(_) => progress.completed.push(BridgeWork::Invocation {
                    connection,
                    procedure,
                }),
                Err(message) => progress.failures.push(BridgeFailure {
                    work: BridgeWork::Invocation {
                        connection,
                        procedure,
                    },
                    message,
                }),
            },
        }
    }

    fn schedule_call(
        &mut self,
        runtime: &mut impl WorldThreadRuntime,
        procedure: u32,
        source: Option<Entity>,
        arguments: Vec<DmValue>,
        call: PendingCall,
        progress: &mut BridgeProgress,
    ) {
        match runtime.schedule(procedure, source, arguments) {
            Ok(task) => {
                self.calls.insert(task, call);
            }
            Err(message) => progress.failures.push(BridgeFailure {
                work: call.work(),
                message,
            }),
        }
    }

    fn finish_constructor(
        &mut self,
        runtime: &mut impl WorldThreadRuntime,
        lifecycle: &mut ClientLifecycle,
        work: ConstructorWork,
        new_result: Option<DmValue>,
        progress: &mut BridgeProgress,
    ) {
        if let Some((connection, client, mob)) = work.client_mob.filter(|_| work.client.is_none()) {
            if let Err(message) = runtime.associate_client_mob(entity_id(client), entity_id(mob)) {
                let _ = runtime.delete_if_live(entity_id(mob));
                let _ = runtime.delete_if_live(entity_id(client));
                let _ = lifecycle.client_creation_failed(connection);
                self.constructors.retain(|queued| {
                    queued
                        .client
                        .is_none_or(|(queued_connection, _)| queued_connection != connection)
                });
                progress.failures.push(BridgeFailure {
                    work: BridgeWork::CreateClient { connection },
                    message: format!("cannot associate constructed client mob: {message}"),
                });
            } else if let Err(error) = lifecycle.associate_mob(connection, Some(mob)) {
                let _ = runtime.delete_if_live(entity_id(mob));
                let _ = runtime.delete_if_live(entity_id(client));
                let _ = lifecycle.client_creation_failed(connection);
                self.constructors.retain(|queued| {
                    queued
                        .client
                        .is_none_or(|(queued_connection, _)| queued_connection != connection)
                });
                progress.failures.push(lifecycle_failure(
                    BridgeWork::CreateClient { connection },
                    error,
                ));
            } else {
                progress.completed.push(BridgeWork::ClientMobAssociated {
                    connection,
                    client,
                    mob,
                });
            }
        } else if let Some((connection, client)) = work.client {
            let created = lifecycle.client_created(connection, client);
            match created {
                Ok(()) => {
                    progress
                        .completed
                        .push(BridgeWork::ClientCreated { connection, client });
                    if let Some((_, _, mob)) = work.client_mob {
                        let dm_mob = match runtime.load_field(entity_id(client), "mob") {
                            Ok(DmValue::Entity(entity)) => Some(runtime_id(entity)),
                            Ok(DmValue::Null) => None,
                            Ok(value) => {
                                progress.failures.push(BridgeFailure {
                                    work: BridgeWork::ClientCreated { connection, client },
                                    message: format!("client.mob is not an entity: {value:?}"),
                                });
                                return;
                            }
                            Err(message) => {
                                progress.failures.push(BridgeFailure {
                                    work: BridgeWork::ClientCreated { connection, client },
                                    message: format!("cannot read client.mob: {message}"),
                                });
                                return;
                            }
                        };
                        if dm_mob.is_some_and(|assigned| assigned != mob) {
                            // DM selected its own mob while client.New was
                            // running. Preserve that authoritative assignment
                            // and discard the unused engine fallback.
                            let _ = runtime.delete_if_live(entity_id(mob));
                        } else if dm_mob.is_none() {
                            if let Err(message) =
                                runtime.associate_client_mob(entity_id(client), entity_id(mob))
                            {
                                progress.failures.push(BridgeFailure {
                                    work: BridgeWork::ClientCreated { connection, client },
                                    message: format!(
                                        "cannot associate constructed client mob: {message}"
                                    ),
                                });
                                return;
                            }
                            if let Err(error) = lifecycle.associate_mob(connection, Some(mob)) {
                                progress.failures.push(lifecycle_failure(
                                    BridgeWork::ClientCreated { connection, client },
                                    error,
                                ));
                                return;
                            }
                            progress.completed.push(BridgeWork::ClientMobAssociated {
                                connection,
                                client,
                                mob,
                            });
                        }
                    }
                    if self.login_procedure.is_some() {
                        let mob = match runtime.load_field(entity_id(client), "mob") {
                            Ok(DmValue::Entity(mob)) => Some(mob),
                            Ok(DmValue::Null) => work
                                .client_mob
                                .map(|(_, _, mob)| entity_id(mob))
                                .or_else(|| {
                                    new_result.and_then(|value| match value {
                                        DmValue::Entity(entity) if entity != entity_id(client) => {
                                            Some(entity)
                                        }
                                        _ => None,
                                    })
                                }),
                            Ok(value) => {
                                progress.failures.push(BridgeFailure {
                                    work: BridgeWork::ClientCreated { connection, client },
                                    message: format!("client.mob is not an entity: {value:?}"),
                                });
                                return;
                            }
                            Err(message) => {
                                progress.failures.push(BridgeFailure {
                                    work: BridgeWork::ClientCreated { connection, client },
                                    message: format!("cannot read client.mob: {message}"),
                                });
                                return;
                            }
                        };
                        let Some(mob) = mob else {
                            progress.failures.push(BridgeFailure {
                                work: BridgeWork::ClientCreated { connection, client },
                                message: "client.New completed without producing client.mob".into(),
                            });
                            return;
                        };
                        if lifecycle
                            .session(connection)
                            .and_then(|session| session.mob)
                            != Some(runtime_id(mob))
                        {
                            if let Err(error) =
                                lifecycle.associate_mob(connection, Some(runtime_id(mob)))
                            {
                                progress.failures.push(lifecycle_failure(
                                    BridgeWork::ClientCreated { connection, client },
                                    error,
                                ));
                                return;
                            }
                            if let Err(message) =
                                runtime.associate_client_mob(entity_id(client), mob)
                            {
                                let _ = lifecycle.associate_mob(connection, None);
                                progress.failures.push(BridgeFailure {
                                    work: BridgeWork::ClientCreated { connection, client },
                                    message: format!("cannot associate client and mob: {message}"),
                                });
                                return;
                            }
                        }
                        match lifecycle.begin_login(connection) {
                            Ok(effect) => {
                                let nested = self.apply_effects(runtime, lifecycle, [effect]);
                                progress.completed.extend(nested.completed);
                                progress.failures.extend(nested.failures);
                            }
                            Err(error) => progress.failures.push(lifecycle_failure(
                                BridgeWork::ClientCreated { connection, client },
                                error,
                            )),
                        }
                    }
                }
                Err(ClientLifecycleError::UnknownConnection(id)) if id == connection => {
                    // Disconnect/shutdown can remove the lifecycle session
                    // while a suspending constructor is still running. The
                    // scheduler result must still be reaped, then its orphaned
                    // entity is deleted on this same world thread. This is an
                    // expected race, not a server/runtime failure.
                    self.delete_client(runtime, client, progress);
                }
                Err(error) => {
                    progress.failures.push(lifecycle_failure(
                        BridgeWork::ClientCreated { connection, client },
                        error,
                    ));
                    self.delete_client(runtime, client, progress);
                }
            }
        } else {
            progress.completed.push(BridgeWork::Constructor {
                entity: work.constructor.entity,
                type_id: work.constructor.type_id,
            });
        }
    }
    fn constructor_failed(
        &mut self,
        runtime: &mut impl WorldThreadRuntime,
        lifecycle: &mut ClientLifecycle,
        work: ConstructorWork,
        message: String,
        progress: &mut BridgeProgress,
    ) {
        let failed_work = if let Some((connection, client, mob)) = work.client_mob {
            let _ = runtime.delete_if_live(entity_id(mob));
            let _ = runtime.delete_if_live(entity_id(client));
            let _ = lifecycle.client_creation_failed(connection);
            self.constructors.retain(|queued| {
                queued
                    .client
                    .is_none_or(|(queued_connection, _)| queued_connection != connection)
            });
            BridgeWork::CreateClient { connection }
        } else if let Some((connection, _)) = work.client {
            let _ = runtime.delete(work.constructor.entity);
            let _ = lifecycle.client_creation_failed(connection);
            BridgeWork::CreateClient { connection }
        } else {
            BridgeWork::Constructor {
                entity: work.constructor.entity,
                type_id: work.constructor.type_id,
            }
        };
        progress.failures.push(BridgeFailure {
            work: failed_work,
            message,
        });
    }
    fn delete_client(
        &self,
        runtime: &mut impl WorldThreadRuntime,
        client: RuntimeEntityId,
        progress: &mut BridgeProgress,
    ) {
        match runtime.delete_if_live(entity_id(client)) {
            Ok(()) => progress.completed.push(BridgeWork::Deleted { client }),
            Err(message) => progress.failures.push(BridgeFailure {
                work: BridgeWork::Deleted { client },
                message,
            }),
        }
    }
}

impl PendingCall {
    fn work(&self) -> BridgeWork {
        match *self {
            Self::Constructor(ref work) => BridgeWork::Constructor {
                entity: work.constructor.entity,
                type_id: work.constructor.type_id,
            },
            Self::Login { connection } => BridgeWork::Login { connection },
            Self::Logout { connection, .. } => BridgeWork::Logout { connection },
            Self::Invocation {
                connection,
                procedure,
            } => BridgeWork::Invocation {
                connection,
                procedure,
            },
        }
    }
}

fn runtime_id(entity: Entity) -> RuntimeEntityId {
    RuntimeEntityId(entity.to_bits())
}
fn entity_id(entity: RuntimeEntityId) -> Entity {
    Entity::from_bits(entity.0)
}
fn lifecycle_failure(work: BridgeWork, error: ClientLifecycleError) -> BridgeFailure {
    BridgeFailure {
        work,
        message: error.to_string(),
    }
}
