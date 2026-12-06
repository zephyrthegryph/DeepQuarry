//! Fail-closed orchestration of the DM world boot sequence.
//!
//! Boot owns publication: clients remain in `WaitingForWorld` until generated
//! globals, the `/world` initializer, the synthetic global initializer, maps,
//! every map constructor, and `/world/New()` have completed successfully.
//! OpenDream embeds BYOND's `world.Genesis()` hook at the correct point inside
//! that global initializer; scheduling it separately would run Genesis twice.

use bevy_ecs::entity::Entity;
use rustydream_ecs::map_loader::{MapLoadLimits, PendingConstructor};
use rustydream_ir::{Program, mir};
use rustydream_server::client_lifecycle::{ClientLifecycle, ClientLifecycleEffect};

use crate::world_thread::{EcsWorldThreadRuntime, WorldTaskId, WorldTaskState, WorldThreadRuntime};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BootPhase {
    GeneratedGlobals,
    GlobalInitializer,
    MapLoad,
    Constructors,
    WorldNew,
    Ready,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BootEntrypoints {
    pub global_initializer: Option<u32>,
    pub world_type: u32,
    pub world_initializer: Option<u32>,
    pub world_new: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum BootError {
    #[error("boot metadata is invalid: {0}")]
    Metadata(String),
    #[error("boot failed in {phase:?}{procedure_text}{entity_text}: {message}")]
    Runtime {
        phase: BootPhase,
        procedure: Option<u32>,
        entity: Option<Entity>,
        message: String,
        procedure_text: String,
        entity_text: String,
    },
}

impl BootError {
    fn runtime(
        phase: BootPhase,
        procedure: Option<u32>,
        entity: Option<Entity>,
        message: impl Into<String>,
    ) -> Self {
        Self::Runtime {
            phase,
            procedure,
            entity,
            message: message.into(),
            procedure_text: procedure
                .map(|id| format!(" (procedure {id})"))
                .unwrap_or_default(),
            entity_text: entity
                .map(|id| format!(" (entity {id:?})"))
                .unwrap_or_default(),
        }
    }
}

/// Additional boot-only operations supplied by the owning world runtime.
pub trait BootRuntime: WorldThreadRuntime {
    /// Install compiler-generated constant/default global values. This phase is
    /// distinct from executing OpenDream's synthetic `<global_init>` proc.
    fn initialize_generated_globals(&mut self) -> Result<(), String>;
    /// Transactionally allocate all maps and return their unpublished objects.
    fn load_maps(
        &mut self,
        program: &Program,
        limits: MapLoadLimits,
    ) -> Result<Vec<PendingConstructor>, String>;
}

#[derive(Clone, Debug)]
enum PendingBootCall {
    GlobalInitializer,
    Constructor {
        constructor: PendingConstructor,
        stage: ConstructorStage,
    },
    WorldInitializer {
        entity: Entity,
    },
    WorldNew {
        entity: Entity,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConstructorStage {
    Initializer,
    New,
}

#[derive(Clone, Debug, PartialEq)]
pub enum BootStatus {
    Starting(BootPhase),
    Ready {
        client_effects: Vec<ClientLifecycleEffect>,
    },
    Failed(BootError),
}

pub struct BootOrchestrator<'a> {
    program: &'a Program,
    limits: MapLoadLimits,
    entrypoints: BootEntrypoints,
    phase: BootPhase,
    pending: Option<(WorldTaskId, PendingBootCall)>,
    constructors: std::collections::VecDeque<PendingConstructor>,
    map_entities: Vec<Entity>,
    world: Option<Entity>,
    terminal: Option<BootStatus>,
}

impl<'a> BootOrchestrator<'a> {
    pub fn new(
        program: &'a Program,
        module: &mir::Module,
        limits: MapLoadLimits,
    ) -> Result<Self, BootError> {
        let entrypoints = resolve_entrypoints(program, module)?;
        Ok(Self {
            program,
            limits,
            entrypoints,
            phase: BootPhase::GeneratedGlobals,
            pending: None,
            constructors: Default::default(),
            map_entities: Vec::new(),
            world: None,
            terminal: None,
        })
    }

    pub fn entrypoints(&self) -> &BootEntrypoints {
        &self.entrypoints
    }
    pub fn phase(&self) -> BootPhase {
        self.phase
    }
    pub fn is_terminal(&self) -> bool {
        self.terminal.is_some()
    }

    /// Advance boot by one world-thread turn. At most one suspending DM call is
    /// active, preserving deterministic constructor and startup ordering.
    pub fn pump(
        &mut self,
        runtime: &mut impl BootRuntime,
        lifecycle: &mut ClientLifecycle,
    ) -> BootStatus {
        if let Some(status) = &self.terminal {
            return status.clone();
        }
        runtime.advance();
        if let Some((task, call)) = self.pending.clone() {
            if let Some(state) = runtime.take_task_state(task) {
                match state {
                    WorldTaskState::Pending => {}
                    WorldTaskState::Complete(_) => {
                        self.pending = None;
                        if let Err(error) = self.complete_call(runtime, call) {
                            return self.fail(runtime, error);
                        }
                    }
                    WorldTaskState::Failed(message) => {
                        let (phase, procedure, entity) = call.context(&self.entrypoints);
                        self.pending = None;
                        return self.fail(
                            runtime,
                            BootError::runtime(phase, procedure, entity, message),
                        );
                    }
                }
            }
            return self.current();
        }

        let result = match self.phase {
            BootPhase::GeneratedGlobals => (|| {
                runtime
                    .initialize_generated_globals()
                    .map_err(|e| BootError::runtime(self.phase, None, None, e))?;
                let world = runtime
                    .allocate(self.entrypoints.world_type)
                    .map_err(|e| BootError::runtime(self.phase, None, None, e))?;
                self.world = Some(world);
                self.phase = BootPhase::GlobalInitializer;
                if let Some(procedure) = self.entrypoints.world_initializer {
                    let task = runtime
                        .schedule(procedure, Some(world), Vec::new())
                        .map_err(|e| {
                            BootError::runtime(
                                BootPhase::GeneratedGlobals,
                                Some(procedure),
                                Some(world),
                                e,
                            )
                        })?;
                    self.pending =
                        Some((task, PendingBootCall::WorldInitializer { entity: world }));
                }
                Ok(())
            })(),
            BootPhase::GlobalInitializer => self.schedule_optional(
                runtime,
                self.entrypoints.global_initializer,
                None,
                PendingBootCall::GlobalInitializer,
                BootPhase::MapLoad,
            ),
            BootPhase::MapLoad => self.load_maps(runtime),
            BootPhase::Constructors => self.schedule_next_constructor(runtime),
            BootPhase::WorldNew => self.schedule_world(runtime),
            BootPhase::Ready => match lifecycle.world_ready() {
                Ok(client_effects) => {
                    let status = BootStatus::Ready { client_effects };
                    self.terminal = Some(status.clone());
                    return status;
                }
                Err(error) => Err(BootError::runtime(
                    BootPhase::Ready,
                    None,
                    self.world,
                    error.to_string(),
                )),
            },
        };
        if let Err(error) = result {
            return self.fail(runtime, error);
        }
        self.current()
    }

    fn current(&self) -> BootStatus {
        BootStatus::Starting(self.phase)
    }

    fn schedule_optional(
        &mut self,
        runtime: &mut impl BootRuntime,
        procedure: Option<u32>,
        source: Option<Entity>,
        call: PendingBootCall,
        next_phase: BootPhase,
    ) -> Result<(), BootError> {
        if let Some(procedure) = procedure {
            let task = runtime
                .schedule(procedure, source, Vec::new())
                .map_err(|e| BootError::runtime(self.phase, Some(procedure), source, e))?;
            self.pending = Some((task, call));
        } else {
            self.phase = next_phase;
        }
        Ok(())
    }

    fn load_maps(&mut self, runtime: &mut impl BootRuntime) -> Result<(), BootError> {
        let constructors = runtime
            .load_maps(self.program, self.limits)
            .map_err(|e| BootError::runtime(BootPhase::MapLoad, None, None, e))?;
        self.map_entities = constructors.iter().map(|c| c.entity).collect();
        self.constructors = constructors.into();
        self.phase = BootPhase::Constructors;
        Ok(())
    }

    fn schedule_next_constructor(
        &mut self,
        runtime: &mut impl BootRuntime,
    ) -> Result<(), BootError> {
        // Most map entities have neither a generated initializer nor New().
        // They require no executable work, so consuming only one per outer
        // server turn made large maps pay hundreds of thousands of empty
        // scheduler passes. Drain the entire no-op prefix while retaining the
        // exact ordering boundary before the next executable constructor.
        let (constructor, procedure, stage) = loop {
            let Some(constructor) = self.constructors.front().copied() else {
                debug_assert!(
                    self.world.is_some(),
                    "world allocated before global initialization"
                );
                self.phase = BootPhase::WorldNew;
                return Ok(());
            };
            if let Some(id) = constructor.initializer {
                break (constructor, id, ConstructorStage::Initializer);
            }
            if let Some(id) = constructor.new_procedure {
                break (constructor, id, ConstructorStage::New);
            }
            self.constructors.pop_front();
        };
        let task = runtime
            .schedule(procedure, Some(constructor.entity), Vec::new())
            .map_err(|e| {
                BootError::runtime(
                    BootPhase::Constructors,
                    Some(procedure),
                    Some(constructor.entity),
                    e,
                )
            })?;
        self.pending = Some((task, PendingBootCall::Constructor { constructor, stage }));
        Ok(())
    }

    fn schedule_world(&mut self, runtime: &mut impl BootRuntime) -> Result<(), BootError> {
        let entity = self.world.expect("world allocated before WorldNew phase");
        if let Some(procedure) = self.entrypoints.world_new {
            let task = runtime
                .schedule(procedure, Some(entity), Vec::new())
                .map_err(|e| {
                    BootError::runtime(BootPhase::WorldNew, Some(procedure), Some(entity), e)
                })?;
            self.pending = Some((task, PendingBootCall::WorldNew { entity }));
        } else {
            self.phase = BootPhase::Ready;
        }
        Ok(())
    }

    fn complete_call(
        &mut self,
        runtime: &mut impl BootRuntime,
        call: PendingBootCall,
    ) -> Result<(), BootError> {
        match call {
            PendingBootCall::GlobalInitializer => self.phase = BootPhase::MapLoad,
            PendingBootCall::Constructor {
                constructor,
                stage: ConstructorStage::Initializer,
            } => {
                if let Some(procedure) = constructor.new_procedure {
                    let task = runtime
                        .schedule(procedure, Some(constructor.entity), Vec::new())
                        .map_err(|e| {
                            BootError::runtime(
                                BootPhase::Constructors,
                                Some(procedure),
                                Some(constructor.entity),
                                e,
                            )
                        })?;
                    self.pending = Some((
                        task,
                        PendingBootCall::Constructor {
                            constructor,
                            stage: ConstructorStage::New,
                        },
                    ));
                } else {
                    self.constructors.pop_front();
                }
            }
            PendingBootCall::Constructor { .. } => {
                self.constructors.pop_front();
            }
            PendingBootCall::WorldInitializer { .. } => {
                self.phase = BootPhase::GlobalInitializer;
            }
            PendingBootCall::WorldNew { .. } => self.phase = BootPhase::Ready,
        }
        Ok(())
    }

    fn fail(&mut self, runtime: &mut impl BootRuntime, error: BootError) -> BootStatus {
        if let Some(world) = self.world.take() {
            let _ = runtime.delete(world);
        }
        for entity in self.map_entities.drain(..).rev() {
            let _ = runtime.delete(entity);
        }
        let status = BootStatus::Failed(error);
        self.terminal = Some(status.clone());
        status
    }
}

impl PendingBootCall {
    fn context(&self, entry: &BootEntrypoints) -> (BootPhase, Option<u32>, Option<Entity>) {
        match *self {
            Self::GlobalInitializer => {
                (BootPhase::GlobalInitializer, entry.global_initializer, None)
            }
            Self::Constructor { constructor, stage } => (
                BootPhase::Constructors,
                match stage {
                    ConstructorStage::Initializer => constructor.initializer,
                    ConstructorStage::New => constructor.new_procedure,
                },
                Some(constructor.entity),
            ),
            Self::WorldInitializer { entity } => (
                BootPhase::GeneratedGlobals,
                entry.world_initializer,
                Some(entity),
            ),
            Self::WorldNew { entity } => (BootPhase::WorldNew, entry.world_new, Some(entity)),
        }
    }
}

pub fn resolve_entrypoints(
    program: &Program,
    module: &mir::Module,
) -> Result<BootEntrypoints, BootError> {
    let global_initializer = module.global_init_procedure().map(|p| p.id);
    if program.global_init_procedure.is_some() != global_initializer.is_some() {
        return Err(BootError::Metadata(
            "IR and verified MIR disagree about <global_init>".into(),
        ));
    }
    let world = program
        .types
        .iter()
        .find(|ty| ty.path == "/world")
        .ok_or_else(|| BootError::Metadata("compiled program has no /world type".into()))?;
    let world_type = world
        .id
        .ok_or_else(|| BootError::Metadata("/world has no type id".into()))?;
    let entrypoints = BootEntrypoints {
        global_initializer,
        world_type,
        world_initializer: resolve_type_initializer(program, world_type),
        world_new: resolve_type_proc(program, world_type, "New"),
    };
    for (label, procedure) in [
        ("<global_init>", entrypoints.global_initializer),
        ("/world initializer", entrypoints.world_initializer),
        ("/world/New", entrypoints.world_new),
    ] {
        if let Some(id) = procedure
            && !module.procedures.iter().any(|candidate| candidate.id == id)
        {
            return Err(BootError::Metadata(format!(
                "{label} resolves to procedure {id}, which is absent from verified MIR"
            )));
        }
    }
    Ok(entrypoints)
}

fn resolve_type_proc(program: &Program, mut type_id: u32, name: &str) -> Option<u32> {
    loop {
        let ty = program.types.iter().find(|ty| ty.id == Some(type_id))?;
        if let Some(id) = ty.procedures.get(name).and_then(|ids| ids.last()) {
            return Some(*id);
        }
        type_id = ty.parent_id?;
    }
}

fn resolve_type_initializer(program: &Program, mut type_id: u32) -> Option<u32> {
    loop {
        let ty = program.types.iter().find(|ty| ty.id == Some(type_id))?;
        if let Some(initializer) = ty.init_procedure {
            return Some(initializer);
        }
        type_id = ty.parent_id?;
    }
}

impl BootRuntime for EcsWorldThreadRuntime<'_> {
    fn initialize_generated_globals(&mut self) -> Result<(), String> {
        // `EcsVm::with_runtime` installs generated constants before yielding
        // the VM. This hook keeps that ordering explicit for every backend.
        Ok(())
    }

    fn load_maps(
        &mut self,
        program: &Program,
        limits: MapLoadLimits,
    ) -> Result<Vec<PendingConstructor>, String> {
        let report =
            rustydream_ecs::map_loader::instantiate_program_maps(self.vm_mut(), program, limits)
                .map_err(|error| error.to_string())?;
        Ok(report.constructors)
    }
}
