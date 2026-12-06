use bevy_ecs::prelude::{Entity, World};
use rustydream_ecs::{DmUiEvent, DmValue, EcsVm, EcsVmError, FiberState, GeneratedRuntime};
use rustydream_ir::mir::{
    self, BasicBlock, BlockId, BlockParameter, BytecodeSpan, CallArguments, CallTarget,
    ConstantValue, ExceptionEdge, Instruction, OpenDreamOperand, Operation, ParameterMetadata,
    Place, Procedure, Terminator, ValueId, ValueType,
};
use std::sync::{Arc, Mutex};

fn ins(result: Option<u32>, operation: Operation) -> Instruction {
    Instruction {
        result: result.map(ValueId),
        result_type: result.map(|_| ValueType::Dynamic),
        operation,
        span: BytecodeSpan { start: 0, end: 1 },
    }
}

#[test]
fn world_time_accumulates_deciseconds_independently_of_host_tick_rate() {
    let mut vm = EcsVm::new(mir::Module::default()).unwrap();
    vm.set_scheduler_tick_duration(std::time::Duration::from_millis(50));
    vm.start_world_time();

    vm.run_ready();
    assert_eq!(vm.world_time(), 0);
    vm.run_ready();
    assert_eq!(vm.world_time(), 1);
}

#[test]
fn background_quantum_yield_does_not_starve_the_next_ready_fiber() {
    let long = Procedure {
        id: 0,
        name: "long_background".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: (0..8)
                .map(|id| {
                    ins(
                        Some(id),
                        Operation::Constant {
                            value: ConstantValue::Number(id as f32),
                        },
                    )
                })
                .collect(),
            terminator: Terminator::Return { value: ValueId(7) },
            exception: None,
        }],
    };
    let short = Procedure {
        id: 1,
        name: "short_background".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![ins(
                Some(0),
                Operation::Constant {
                    value: ConstantValue::Number(42.0),
                },
            )],
            terminator: Terminator::Return { value: ValueId(0) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::with_runtime(
        mir::Module {
            procedures: vec![long, short],
            ..Default::default()
        },
        PromptRuntime(Arc::new(Mutex::new(Vec::new()))),
    )
    .unwrap();
    vm.set_scheduler_quantum(1);
    let long_fiber = vm.spawn(0).unwrap();
    let short_fiber = vm.spawn(1).unwrap();

    vm.run_ready();

    assert_eq!(vm.fiber_state(long_fiber), Some(&FiberState::Ready));
    assert_eq!(
        vm.fiber_state(short_fiber),
        Some(&FiberState::Complete(DmValue::Number(42.0)))
    );
}

#[test]
fn host_slice_yield_does_not_interleave_an_unslept_dm_fiber() {
    let procedure = |id: u32, name: &str, value: f32| Procedure {
        id,
        name: name.into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![ins(
                Some(0),
                Operation::Constant {
                    value: ConstantValue::Number(value),
                },
            )],
            terminator: Terminator::Return { value: ValueId(0) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::with_runtime(
        mir::Module {
            procedures: vec![procedure(0, "first", 1.0), procedure(1, "second", 2.0)],
            ..Default::default()
        },
        PromptRuntime(Arc::new(Mutex::new(Vec::new()))),
    )
    .unwrap();
    let first = vm.spawn(0).unwrap();
    let second = vm.spawn(1).unwrap();

    vm.set_scheduler_wall_slice(std::time::Duration::ZERO);
    vm.run_scheduler_slice();
    vm.run_scheduler_slice();

    assert_eq!(vm.fiber_state(first), Some(&FiberState::Ready));
    assert_eq!(vm.fiber_state(second), Some(&FiberState::Ready));

    vm.set_scheduler_wall_slice(std::time::Duration::from_secs(1));
    vm.run_scheduler_slice();
    assert_eq!(
        vm.fiber_state(first),
        Some(&FiberState::Complete(DmValue::Number(1.0)))
    );
    assert_eq!(
        vm.fiber_state(second),
        Some(&FiberState::Complete(DmValue::Number(2.0)))
    );
}

#[test]
fn full_native_runtime_lists_survive_quantum_boundaries() {
    let mut instructions = (0..8)
        .map(|id| {
            ins(
                Some(id),
                Operation::Constant {
                    value: ConstantValue::Null,
                },
            )
        })
        .collect::<Vec<_>>();
    instructions.push(ins(
        Some(8),
        Operation::CreateList {
            values: (0..8).map(ValueId).collect(),
        },
    ));
    instructions.push(ins(
        Some(9),
        Operation::Call {
            target: CallTarget::Global(1),
            arguments: CallArguments::Positional(vec![]),
        },
    ));
    instructions.extend((10..18).map(|id| {
        ins(
            Some(id),
            Operation::Constant {
                value: ConstantValue::Null,
            },
        )
    }));
    instructions.push(ins(
        Some(18),
        Operation::CreateList {
            values: vec![ValueId(8), ValueId(10)],
        },
    ));
    let procedure = Procedure {
        id: 0,
        name: "resident_list_across_quantum".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions,
            terminator: Terminator::Return { value: ValueId(18) },
            exception: None,
        }],
    };
    let child = Procedure {
        id: 1,
        name: "safepoint_child".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![ins(
                Some(0),
                Operation::Constant {
                    value: ConstantValue::Null,
                },
            )],
            terminator: Terminator::Return { value: ValueId(0) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::new(mir::Module {
        procedures: vec![procedure, child],
        ..Default::default()
    })
    .unwrap();
    vm.set_full_native_enabled(true);
    vm.set_scheduler_quantum(1);
    let fiber = vm.spawn(0).unwrap();

    vm.run_ready();
    assert_eq!(vm.fiber_state(fiber), Some(&FiberState::Ready));
    for _ in 0..4 {
        vm.run_ready();
        if matches!(vm.fiber_state(fiber), Some(FiberState::Complete(_))) {
            break;
        }
    }
    assert!(
        matches!(
            vm.fiber_state(fiber),
            Some(FiberState::Complete(DmValue::List(_)))
        ),
        "final fiber state: {:?}",
        vm.fiber_state(fiber)
    );
    assert_eq!(vm.native_activation_counts(), (1, 0));
    assert_eq!(vm.native_continuation_allocation_counts(), (1, 0));
}

#[test]
fn native_loop_resumes_at_safepoint_without_losing_caller_state() {
    let parameter = |value| BlockParameter {
        value: ValueId(value),
        ty: ValueType::Number,
    };
    let caller = Procedure {
        id: 0,
        name: "caller".into(),
        argument_count: 1,
        parameters: vec![ParameterMetadata {
            name: "count".into(),
            default: None,
        }],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            exception: None,
            instructions: vec![
                ins(
                    Some(0),
                    Operation::Load {
                        place: Place::Argument(0),
                    },
                ),
                ins(
                    Some(1),
                    Operation::Call {
                        target: CallTarget::Global(20),
                        arguments: CallArguments::Positional(vec![ValueId(0)]),
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(1) },
        }],
    };
    let countdown = Procedure {
        id: 20,
        name: "countdown".into(),
        argument_count: 1,
        parameters: vec![ParameterMetadata {
            name: "count".into(),
            default: None,
        }],
        local_count: 1,
        entry: BlockId(0),
        blocks: vec![
            BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                exception: None,
                instructions: vec![ins(
                    Some(2),
                    Operation::Load {
                        place: Place::Argument(0),
                    },
                )],
                terminator: Terminator::Jump {
                    target: BlockId(1),
                    arguments: vec![ValueId(2)],
                },
            },
            BasicBlock {
                id: BlockId(1),
                bytecode_offset: 1,
                parameters: vec![parameter(3)],
                instructions: vec![],
                exception: None,
                terminator: Terminator::Branch {
                    condition: ValueId(3),
                    when_true: BlockId(2),
                    true_arguments: vec![ValueId(3)],
                    when_false: BlockId(3),
                    false_arguments: vec![ValueId(3)],
                },
            },
            BasicBlock {
                id: BlockId(2),
                bytecode_offset: 2,
                parameters: vec![parameter(4)],
                exception: None,
                instructions: vec![
                    ins(
                        Some(5),
                        Operation::Constant {
                            value: ConstantValue::Number(1.0),
                        },
                    ),
                    ins(
                        Some(6),
                        Operation::Binary {
                            operation: mir::BinaryOperation::Subtract,
                            lhs: ValueId(4),
                            rhs: ValueId(5),
                        },
                    ),
                    ins(
                        None,
                        Operation::Store {
                            place: Place::Local(0),
                            value: ValueId(6),
                        },
                    ),
                    ins(
                        Some(8),
                        Operation::Load {
                            place: Place::Local(0),
                        },
                    ),
                    ins(
                        None,
                        Operation::Store {
                            place: Place::Global(0),
                            value: ValueId(8),
                        },
                    ),
                ],
                terminator: Terminator::Jump {
                    target: BlockId(1),
                    arguments: vec![ValueId(8)],
                },
            },
            BasicBlock {
                id: BlockId(3),
                bytecode_offset: 3,
                parameters: vec![parameter(7)],
                instructions: vec![],
                exception: None,
                terminator: Terminator::Return { value: ValueId(7) },
            },
        ],
    };
    let mut vm = EcsVm::new(mir::Module {
        global_count: 1,
        procedures: vec![caller, countdown],
        ..Default::default()
    })
    .unwrap();
    assert!(vm.native_compiled_count() >= 1);
    vm.set_full_native_enabled(true);
    vm.set_profile_interval(Some(1));
    vm.set_scheduler_quantum(2);
    let fiber = vm
        .spawn_with_context(0, vec![DmValue::Number(4.0)], None)
        .unwrap();
    for _ in 0..32 {
        vm.run_ready();
        if matches!(vm.fiber_state(fiber), Some(FiberState::Complete(_))) {
            break;
        }
    }
    assert_eq!(
        vm.fiber_state(fiber),
        Some(&FiberState::Complete(DmValue::Number(0.0)))
    );
    let profile = vm.native_intrinsic_profile();
    assert!(
        profile
            .iter()
            .any(|(name, count)| name == "ordinary_capture_safepoint" && *count >= 1),
        "native profile: {profile:?}"
    );
    assert_eq!(vm.native_activation_counts(), (1, 0));
    assert_eq!(vm.native_continuation_allocation_counts(), (2, 0));
}

#[test]
fn wall_deadline_yields_without_consuming_or_losing_the_frame() {
    let procedure = Procedure {
        id: 0,
        name: "wall_bounded".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![ins(
                Some(0),
                Operation::Constant {
                    value: ConstantValue::Number(42.0),
                },
            )],
            terminator: Terminator::Return { value: ValueId(0) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::with_runtime(
        mir::Module {
            procedures: vec![procedure],
            ..Default::default()
        },
        PromptRuntime(Arc::new(Mutex::new(Vec::new()))),
    )
    .unwrap();
    let fiber = vm.spawn(0).unwrap();

    vm.set_scheduler_wall_slice(std::time::Duration::ZERO);
    vm.run_scheduler_slice();
    assert_eq!(vm.fiber_state(fiber), Some(&FiberState::Ready));

    vm.set_scheduler_wall_slice(std::time::Duration::from_secs(1));
    vm.run_scheduler_slice();
    assert_eq!(
        vm.fiber_state(fiber),
        Some(&FiberState::Complete(DmValue::Number(42.0)))
    );
}

#[test]
fn prompt_suspends_and_resumes_the_exact_mir_value() {
    let procedure = Procedure {
        id: 0,
        name: "ask".into(),
        argument_count: 1,
        parameters: vec![mir::ParameterMetadata {
            name: "recipient".into(),
            default: None,
        }],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![
                ins(
                    Some(0),
                    Operation::Constant {
                        value: ConstantValue::String(0),
                    },
                ),
                ins(
                    Some(1),
                    Operation::Constant {
                        value: ConstantValue::String(1),
                    },
                ),
                ins(
                    Some(2),
                    Operation::Constant {
                        value: ConstantValue::String(2),
                    },
                ),
                ins(
                    Some(3),
                    Operation::Load {
                        place: Place::Argument(0),
                    },
                ),
                ins(
                    Some(4),
                    Operation::Constant {
                        value: ConstantValue::Null,
                    },
                ),
                ins(
                    Some(5),
                    Operation::OpenDream {
                        opcode: 0x45,
                        operands: vec![OpenDreamOperand::Type(0x3)],
                        inputs: vec![ValueId(0), ValueId(1), ValueId(2), ValueId(3), ValueId(4)],
                        output_count: 1,
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(5) },
            exception: None,
        }],
    };
    let events = Arc::new(Mutex::new(Vec::new()));
    let mut vm = EcsVm::with_runtime(
        mir::Module {
            strings: vec!["default".into(), "Title".into(), "Question".into()],
            procedures: vec![procedure],
            ..Default::default()
        },
        PromptRuntime(events.clone()),
    )
    .unwrap();
    vm.set_full_native_enabled(true);
    let user = vm.allocate(1).unwrap();
    let fiber = vm
        .spawn_reusable_with_execution_context(
            0,
            vec![DmValue::Entity(user)],
            Some(user),
            Some(user),
        )
        .unwrap();

    vm.run_ready();
    assert_eq!(vm.fiber_state(fiber), Some(&FiberState::WaitingForInput(1)));
    assert!(matches!(
        &events.lock().unwrap()[0],
        DmUiEvent::Prompt { prompt_id: 1, title, message, .. }
            if title == "Title" && message == "Question"
    ));
    vm.resume_prompt(1, DmValue::String("answer".into()))
        .unwrap();
    vm.run_ready();
    assert_eq!(
        vm.take_finished_reusable_fiber(fiber),
        Some(FiberState::Complete(DmValue::String("answer".into())))
    );
}

#[test]
fn nested_prompt_preserves_caller_and_callee_frames() {
    let caller = Procedure {
        id: 0,
        name: "caller".into(),
        argument_count: 1,
        parameters: vec![mir::ParameterMetadata {
            name: "recipient".into(),
            default: None,
        }],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![
                ins(
                    Some(0),
                    Operation::Load {
                        place: Place::Argument(0),
                    },
                ),
                ins(
                    Some(1),
                    Operation::Call {
                        target: CallTarget::Global(1),
                        arguments: CallArguments::Positional(vec![ValueId(0)]),
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(1) },
            exception: None,
        }],
    };
    let callee = Procedure {
        id: 1,
        name: "callee".into(),
        argument_count: 1,
        parameters: vec![mir::ParameterMetadata {
            name: "recipient".into(),
            default: None,
        }],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![
                ins(
                    Some(0),
                    Operation::Constant {
                        value: ConstantValue::String(0),
                    },
                ),
                ins(
                    Some(1),
                    Operation::Constant {
                        value: ConstantValue::String(1),
                    },
                ),
                ins(
                    Some(2),
                    Operation::Constant {
                        value: ConstantValue::String(2),
                    },
                ),
                ins(
                    Some(3),
                    Operation::Load {
                        place: Place::Argument(0),
                    },
                ),
                ins(
                    Some(4),
                    Operation::Constant {
                        value: ConstantValue::Null,
                    },
                ),
                ins(
                    Some(5),
                    Operation::OpenDream {
                        opcode: 0x45,
                        operands: vec![OpenDreamOperand::Type(0x3)],
                        inputs: vec![ValueId(0), ValueId(1), ValueId(2), ValueId(3), ValueId(4)],
                        output_count: 1,
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(5) },
            exception: None,
        }],
    };
    let events = Arc::new(Mutex::new(Vec::new()));
    let mut vm = EcsVm::with_runtime(
        mir::Module {
            strings: vec!["default".into(), "Nested".into(), "Question".into()],
            procedures: vec![caller, callee],
            ..Default::default()
        },
        PromptRuntime(events),
    )
    .unwrap();
    let user = vm.allocate(1).unwrap();
    let fiber = vm
        .spawn_with_context(0, vec![DmValue::Entity(user)], Some(user))
        .unwrap();

    vm.run_ready();
    assert_eq!(vm.fiber_state(fiber), Some(&FiberState::WaitingForInput(1)));
    vm.resume_prompt(1, DmValue::String("nested answer".into()))
        .unwrap();
    vm.run_ready();
    assert_eq!(
        vm.fiber_state(fiber),
        Some(&FiberState::Complete(DmValue::String(
            "nested answer".into()
        )))
    );
}

#[test]
fn nested_mir_call_resumes_across_quantum_exhaustion() {
    let caller = Procedure {
        id: 0,
        name: "caller".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![ins(
                Some(0),
                Operation::Call {
                    target: CallTarget::Global(1),
                    arguments: CallArguments::Positional(vec![]),
                },
            )],
            terminator: Terminator::Return { value: ValueId(0) },
            exception: None,
        }],
    };
    let callee = Procedure {
        id: 1,
        name: "callee".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: (0..12)
                .map(|id| {
                    ins(
                        Some(id),
                        Operation::Constant {
                            value: ConstantValue::Number(id as f32),
                        },
                    )
                })
                .collect(),
            terminator: Terminator::Return { value: ValueId(11) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::new(mir::Module {
        procedures: vec![caller, callee],
        ..Default::default()
    })
    .unwrap();
    vm.set_full_native_enabled(true);
    vm.set_scheduler_quantum(2);
    let fiber = vm.spawn(0).unwrap();
    for _ in 0..20 {
        vm.run_ready();
        if matches!(vm.fiber_state(fiber), Some(FiberState::Complete(_))) {
            break;
        }
    }
    assert_eq!(
        vm.fiber_state(fiber),
        Some(&FiberState::Complete(DmValue::Number(11.0)))
    );
}

struct PromptRuntime(Arc<Mutex<Vec<DmUiEvent>>>);

impl GeneratedRuntime for PromptRuntime {
    fn initialize_entity(
        &self,
        _world: &mut World,
        _entity: Entity,
        type_id: u32,
    ) -> Result<(), EcsVmError> {
        (type_id == 1)
            .then_some(())
            .ok_or(EcsVmError::UnknownType(type_id))
    }
    fn transition_entity(
        &self,
        _world: &mut World,
        _entity: Entity,
        _from_type: u32,
        to_type: u32,
    ) -> Result<(), EcsVmError> {
        (to_type == 1)
            .then_some(())
            .ok_or(EcsVmError::UnknownType(to_type))
    }
    fn load_field(
        &self,
        _world: &World,
        _entity: Entity,
        name: &str,
    ) -> Result<DmValue, EcsVmError> {
        Err(EcsVmError::UnknownField(name.into()))
    }
    fn store_field(
        &self,
        _world: &mut World,
        _entity: Entity,
        name: &str,
        _value: DmValue,
    ) -> Result<(), EcsVmError> {
        Err(EcsVmError::UnknownField(name.into()))
    }
    fn is_subtype(&self, type_id: u32, expected: u32) -> bool {
        type_id == expected
    }
    fn resolve_type_query(
        &self,
        query: &rustydream_native_core::TypeQuery,
    ) -> rustydream_native_core::ResolvedTypeQuery {
        match query {
            rustydream_native_core::TypeQuery::Path(path) if path == "/mob" => {
                rustydream_native_core::ResolvedTypeQuery::Type(1)
            }
            _ => rustydream_native_core::ResolvedTypeQuery::Ignored,
        }
    }
    fn ui_event(&self, _world: &mut World, event: DmUiEvent) -> Result<(), EcsVmError> {
        self.0.lock().unwrap().push(event);
        Ok(())
    }
}

#[test]
fn usr_is_preserved_when_virtual_dispatch_changes_src() {
    let parent = Procedure {
        id: 0,
        name: "parent".into(),
        argument_count: 1,
        parameters: vec![mir::ParameterMetadata {
            name: "receiver".into(),
            default: None,
        }],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![
                ins(
                    Some(0),
                    Operation::Load {
                        place: Place::Argument(0),
                    },
                ),
                ins(
                    Some(1),
                    Operation::Call {
                        target: CallTarget::Virtual {
                            receiver: ValueId(0),
                            name: 0,
                        },
                        arguments: CallArguments::None,
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(1) },
            exception: None,
        }],
    };
    let child = Procedure {
        id: 1,
        name: "read_usr".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![ins(
                Some(0),
                Operation::OpenDream {
                    opcode: 0x06,
                    operands: vec![OpenDreamOperand::Reference {
                        kind: 3,
                        payload: None,
                    }],
                    inputs: vec![],
                    output_count: 1,
                },
            )],
            terminator: Terminator::Return { value: ValueId(0) },
            exception: None,
        }],
    };
    let dereference_usr = Procedure {
        id: 2,
        name: "dereference_usr".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![ins(
                Some(0),
                Operation::OpenDream {
                    opcode: 0x86,
                    operands: vec![
                        OpenDreamOperand::Reference {
                            kind: 3,
                            payload: None,
                        },
                        OpenDreamOperand::String(1),
                    ],
                    inputs: vec![],
                    output_count: 1,
                },
            )],
            terminator: Terminator::Return { value: ValueId(0) },
            exception: None,
        }],
    };
    let assign_usr = Procedure {
        id: 3,
        name: "assign_usr".into(),
        argument_count: 1,
        parameters: vec![mir::ParameterMetadata {
            name: "replacement".into(),
            default: None,
        }],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![
                ins(
                    Some(0),
                    Operation::Load {
                        place: Place::Argument(0),
                    },
                ),
                ins(
                    None,
                    Operation::OpenDream {
                        opcode: 0x85,
                        operands: vec![OpenDreamOperand::Reference {
                            kind: 3,
                            payload: None,
                        }],
                        inputs: vec![ValueId(0)],
                        output_count: 0,
                    },
                ),
                ins(
                    Some(1),
                    Operation::OpenDream {
                        opcode: 0x06,
                        operands: vec![OpenDreamOperand::Reference {
                            kind: 3,
                            payload: None,
                        }],
                        inputs: vec![],
                        output_count: 1,
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(1) },
            exception: None,
        }],
    };
    let clear_usr_then_call = Procedure {
        id: 4,
        name: "clear_usr_then_call".into(),
        argument_count: 1,
        parameters: vec![mir::ParameterMetadata {
            name: "receiver".into(),
            default: None,
        }],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![
                ins(
                    Some(0),
                    Operation::Constant {
                        value: ConstantValue::Null,
                    },
                ),
                ins(
                    None,
                    Operation::OpenDream {
                        opcode: 0x85,
                        operands: vec![OpenDreamOperand::Reference {
                            kind: 3,
                            payload: None,
                        }],
                        inputs: vec![ValueId(0)],
                        output_count: 0,
                    },
                ),
                ins(
                    Some(1),
                    Operation::Load {
                        place: Place::Argument(0),
                    },
                ),
                ins(
                    Some(2),
                    Operation::Call {
                        target: CallTarget::Virtual {
                            receiver: ValueId(1),
                            name: 0,
                        },
                        arguments: CallArguments::None,
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(2) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::with_runtime(
        mir::Module {
            strings: vec!["read_usr".into(), "identity".into()],
            procedures: vec![
                parent,
                child,
                dereference_usr,
                assign_usr,
                clear_usr_then_call,
            ],
            ..Default::default()
        },
        UsrRuntime,
    )
    .unwrap();
    let user = vm.allocate(1).unwrap();
    let receiver = vm.allocate(1).unwrap();

    assert_eq!(
        vm.invoke_with_source(0, user, vec![DmValue::Entity(receiver)])
            .unwrap(),
        DmValue::Entity(user)
    );

    let fiber = vm
        .spawn_reusable_with_execution_context(1, vec![], Some(receiver), Some(user))
        .unwrap();
    vm.run_ready();
    assert_eq!(
        vm.take_finished_reusable_fiber(fiber),
        Some(FiberState::Complete(DmValue::Entity(user)))
    );
    let fiber = vm
        .spawn_reusable_with_execution_context(2, vec![], Some(receiver), Some(user))
        .unwrap();
    vm.run_ready();
    assert_eq!(
        vm.take_finished_reusable_fiber(fiber),
        Some(FiberState::Complete(DmValue::Entity(user)))
    );
    let fiber = vm
        .spawn_reusable_with_execution_context(
            3,
            vec![DmValue::Entity(receiver)],
            Some(user),
            Some(user),
        )
        .unwrap();
    vm.run_ready();
    assert_eq!(
        vm.take_finished_reusable_fiber(fiber),
        Some(FiberState::Complete(DmValue::Entity(receiver)))
    );
    assert_eq!(
        vm.invoke_with_source(4, user, vec![DmValue::Entity(receiver)])
            .unwrap(),
        DmValue::Null,
        "an explicitly cleared usr must not fall back to the new call source",
    );
}

struct UsrRuntime;

impl GeneratedRuntime for UsrRuntime {
    fn initialize_entity(
        &self,
        _world: &mut World,
        _entity: Entity,
        type_id: u32,
    ) -> Result<(), EcsVmError> {
        (type_id == 1)
            .then_some(())
            .ok_or(EcsVmError::UnknownType(type_id))
    }

    fn transition_entity(
        &self,
        _world: &mut World,
        _entity: Entity,
        _from_type: u32,
        to_type: u32,
    ) -> Result<(), EcsVmError> {
        (to_type == 1)
            .then_some(())
            .ok_or(EcsVmError::UnknownType(to_type))
    }

    fn load_field(
        &self,
        _world: &World,
        entity: Entity,
        name: &str,
    ) -> Result<DmValue, EcsVmError> {
        if name == "identity" {
            Ok(DmValue::Entity(entity))
        } else {
            Err(EcsVmError::UnknownField(name.into()))
        }
    }

    fn store_field(
        &self,
        _world: &mut World,
        _entity: Entity,
        name: &str,
        _value: DmValue,
    ) -> Result<(), EcsVmError> {
        Err(EcsVmError::UnknownField(name.into()))
    }

    fn is_subtype(&self, type_id: u32, expected: u32) -> bool {
        type_id == expected
    }

    fn resolve_proc(&self, type_id: u32, name: &str, override_index: usize) -> Option<u32> {
        (type_id == 1 && name == "read_usr" && override_index == 0).then_some(1)
    }
}

#[test]
fn spawn_creates_delayed_resumable_fiber_and_continues_parent() {
    let procedure = Procedure {
        id: 0,
        name: "spawn_test".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![
            BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                instructions: vec![ins(
                    Some(0),
                    Operation::Constant {
                        value: ConstantValue::Number(2.0),
                    },
                )],
                terminator: Terminator::Spawn {
                    delay: ValueId(0),
                    body: BlockId(1),
                    body_arguments: vec![],
                    continuation: BlockId(2),
                    continuation_arguments: vec![],
                },
                exception: None,
            },
            BasicBlock {
                id: BlockId(1),
                bytecode_offset: 1,
                parameters: vec![],
                instructions: vec![ins(
                    Some(1),
                    Operation::Constant {
                        value: ConstantValue::Number(9.0),
                    },
                )],
                terminator: Terminator::Return { value: ValueId(1) },
                exception: None,
            },
            BasicBlock {
                id: BlockId(2),
                bytecode_offset: 2,
                parameters: vec![],
                instructions: vec![ins(
                    Some(2),
                    Operation::Constant {
                        value: ConstantValue::Number(1.0),
                    },
                )],
                terminator: Terminator::Return { value: ValueId(2) },
                exception: None,
            },
        ],
    };
    let mut vm = EcsVm::new(mir::Module {
        procedures: vec![procedure],
        ..Default::default()
    })
    .unwrap();
    vm.set_full_native_enabled(true);
    let parent = vm.spawn(0).unwrap();
    vm.run_ready();
    assert_eq!(
        vm.fiber_state(parent),
        Some(&FiberState::Complete(DmValue::Number(1.0)))
    );
    let child = vm
        .world()
        .iter_entities()
        .find(|entity| entity.id() != parent && entity.contains::<rustydream_ecs::MirFiber>())
        .map(|entity| entity.id())
        .unwrap();
    assert_eq!(vm.fiber_state(child), Some(&FiberState::Ready));
    vm.run_ready();
    assert_eq!(vm.fiber_state(child), Some(&FiberState::Ready));
    vm.run_ready();
    assert_eq!(vm.fiber_state(child), None);
    assert!(vm.world().get_entity(child).is_err());
}

#[test]
fn opendream_sleep_stub_suspends_and_resumes_the_call_stack() {
    let parent = Procedure {
        id: 0,
        name: "parent".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![
                ins(
                    Some(0),
                    Operation::Constant {
                        value: ConstantValue::Number(2.0),
                    },
                ),
                ins(
                    Some(1),
                    Operation::Call {
                        target: CallTarget::Global(1),
                        arguments: CallArguments::Positional(vec![ValueId(0)]),
                    },
                ),
                ins(
                    Some(2),
                    Operation::Constant {
                        value: ConstantValue::Number(42.0),
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(2) },
            exception: None,
        }],
    };
    let sleep = Procedure {
        id: 1,
        name: "sleep".into(),
        argument_count: 1,
        parameters: vec![mir::ParameterMetadata {
            name: "Delay".into(),
            default: None,
        }],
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
                    value: ConstantValue::Null,
                },
                span: BytecodeSpan { start: 0, end: 0 },
            }],
            terminator: Terminator::Return { value: ValueId(0) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::new(mir::Module {
        procedures: vec![parent, sleep],
        ..Default::default()
    })
    .unwrap();
    vm.set_full_native_enabled(true);
    let fiber = vm.spawn(0).unwrap();

    vm.run_ready();
    assert_eq!(vm.fiber_state(fiber), Some(&FiberState::Ready));
    let (continuations, dense_slots, sparse_spills) = vm.native_suspension_storage_counts();
    assert!(continuations > 0);
    assert_eq!(dense_slots, 0);
    assert!(sparse_spills <= 1);
    vm.run_ready();
    assert_eq!(vm.fiber_state(fiber), Some(&FiberState::Ready));
    vm.run_ready();
    assert_eq!(
        vm.fiber_state(fiber),
        Some(&FiberState::Complete(DmValue::Number(42.0)))
    );
}

#[test]
fn full_native_range_enumerator_survives_sleeping_child_calls() {
    let parent = Procedure {
        id: 0,
        name: "range_parent".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 1,
        entry: BlockId(0),
        blocks: vec![
            BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                instructions: vec![
                    Instruction {
                        result: Some(ValueId(0)),
                        result_type: Some(ValueType::Tuple(vec![
                            ValueType::Dynamic,
                            ValueType::Dynamic,
                            ValueType::Dynamic,
                        ])),
                        operation: Operation::OpenDream {
                            opcode: 0x88,
                            operands: vec![
                                OpenDreamOperand::Integer(3),
                                OpenDreamOperand::Float(1.0),
                                OpenDreamOperand::Float(4.0),
                                OpenDreamOperand::Float(1.0),
                            ],
                            inputs: vec![],
                            output_count: 3,
                        },
                        span: BytecodeSpan { start: 0, end: 1 },
                    },
                    ins(
                        Some(1),
                        Operation::TupleElement {
                            tuple: ValueId(0),
                            index: 0,
                        },
                    ),
                    ins(
                        Some(2),
                        Operation::TupleElement {
                            tuple: ValueId(0),
                            index: 1,
                        },
                    ),
                    ins(
                        Some(3),
                        Operation::TupleElement {
                            tuple: ValueId(0),
                            index: 2,
                        },
                    ),
                    ins(
                        None,
                        Operation::OpenDream {
                            opcode: 0x1b,
                            operands: vec![OpenDreamOperand::Enumerator(0)],
                            inputs: vec![ValueId(1), ValueId(2), ValueId(3)],
                            output_count: 0,
                        },
                    ),
                ],
                terminator: Terminator::Jump {
                    target: BlockId(1),
                    arguments: vec![],
                },
                exception: None,
            },
            BasicBlock {
                id: BlockId(1),
                bytecode_offset: 1,
                parameters: vec![],
                instructions: vec![],
                terminator: Terminator::OpenDreamBranch {
                    opcode: 0x3b,
                    operands: vec![
                        OpenDreamOperand::Enumerator(0),
                        OpenDreamOperand::Reference {
                            kind: 9,
                            payload: Some(0),
                        },
                    ],
                    inputs: vec![],
                    condition: None,
                    fallthrough: BlockId(2),
                    fallthrough_arguments: vec![],
                    target: BlockId(3),
                    target_arguments: vec![],
                },
                exception: None,
            },
            BasicBlock {
                id: BlockId(2),
                bytecode_offset: 2,
                parameters: vec![],
                instructions: vec![
                    ins(
                        Some(4),
                        Operation::Load {
                            place: Place::Local(0),
                        },
                    ),
                    ins(
                        None,
                        Operation::Store {
                            place: Place::Global(0),
                            value: ValueId(4),
                        },
                    ),
                    ins(
                        Some(5),
                        Operation::Constant {
                            value: ConstantValue::Number(1.0),
                        },
                    ),
                    ins(
                        Some(6),
                        Operation::Call {
                            target: CallTarget::Global(1),
                            arguments: CallArguments::Positional(vec![ValueId(5)]),
                        },
                    ),
                ],
                terminator: Terminator::Jump {
                    target: BlockId(1),
                    arguments: vec![],
                },
                exception: None,
            },
            BasicBlock {
                id: BlockId(3),
                bytecode_offset: 3,
                parameters: vec![],
                instructions: vec![
                    ins(
                        None,
                        Operation::OpenDream {
                            opcode: 0x3c,
                            operands: vec![OpenDreamOperand::Enumerator(0)],
                            inputs: vec![],
                            output_count: 0,
                        },
                    ),
                    ins(
                        Some(7),
                        Operation::Load {
                            place: Place::Global(0),
                        },
                    ),
                ],
                terminator: Terminator::Return { value: ValueId(7) },
                exception: None,
            },
        ],
    };
    let worker = Procedure {
        id: 1,
        name: "worker".into(),
        argument_count: 1,
        parameters: vec![ParameterMetadata {
            name: "Delay".into(),
            default: None,
        }],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![
                ins(
                    Some(0),
                    Operation::Load {
                        place: Place::Argument(0),
                    },
                ),
                ins(
                    Some(1),
                    Operation::Call {
                        target: CallTarget::Global(2),
                        arguments: CallArguments::Positional(vec![ValueId(0)]),
                    },
                ),
                ins(
                    Some(2),
                    Operation::Constant {
                        value: ConstantValue::Null,
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(2) },
            exception: None,
        }],
    };
    let sleep = Procedure {
        id: 2,
        name: "sleep".into(),
        argument_count: 1,
        parameters: vec![ParameterMetadata {
            name: "Delay".into(),
            default: None,
        }],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![ins(
                Some(0),
                Operation::Constant {
                    value: ConstantValue::Null,
                },
            )],
            terminator: Terminator::Return { value: ValueId(0) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::new(mir::Module {
        global_count: 1,
        procedures: vec![parent, worker, sleep],
        ..Default::default()
    })
    .unwrap();
    vm.set_full_native_enabled(true);
    let fiber = vm.spawn(0).unwrap();

    for _ in 0..16 {
        vm.run_ready();
        if matches!(vm.fiber_state(fiber), Some(FiberState::Complete(_))) {
            break;
        }
    }
    assert_eq!(
        vm.fiber_state(fiber),
        Some(&FiberState::Complete(DmValue::Number(4.0)))
    );
}

#[test]
fn uncaught_dm_runtime_error_aborts_only_the_current_proc() {
    let caller = Procedure {
        id: 0,
        name: "caller".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![
                ins(
                    Some(0),
                    Operation::Call {
                        target: CallTarget::Global(1),
                        arguments: CallArguments::None,
                    },
                ),
                ins(
                    Some(1),
                    Operation::Constant {
                        value: ConstantValue::Number(42.0),
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(1) },
            exception: None,
        }],
    };
    let failing_callee = Procedure {
        id: 1,
        name: "failing_callee".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![
                ins(
                    Some(0),
                    Operation::Constant {
                        value: ConstantValue::Null,
                    },
                ),
                ins(
                    Some(1),
                    Operation::Call {
                        target: CallTarget::Virtual {
                            receiver: ValueId(0),
                            name: 0,
                        },
                        arguments: CallArguments::None,
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(1) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::new(mir::Module {
        strings: vec!["missing".into()],
        procedures: vec![caller, failing_callee],
        ..Default::default()
    })
    .unwrap();

    assert_eq!(vm.invoke(0, vec![]).unwrap(), DmValue::Number(42.0));
    let errors = vm.drain_runtime_errors();
    assert_eq!(errors.len(), 1);
    assert!(errors[0].contains("failing_callee"));
    assert!(errors[0].contains("virtual call `missing` on Null"));
}

#[test]
fn disable_waitfor_procedure_runs_inline_until_a_real_suspension() {
    let parent = Procedure {
        id: 0,
        name: "parent".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![ins(
                Some(0),
                Operation::Call {
                    target: CallTarget::Global(1),
                    arguments: CallArguments::None,
                },
            )],
            terminator: Terminator::Return { value: ValueId(0) },
            exception: None,
        }],
    };
    let child = Procedure {
        id: 1,
        name: "background".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![
                ins(
                    Some(0),
                    Operation::Constant {
                        value: ConstantValue::Number(9.0),
                    },
                ),
                ins(
                    Some(1),
                    Operation::Constant {
                        value: ConstantValue::Number(10.0),
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(1) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::new(mir::Module {
        procedure_attributes: [(1, 1 << 5)].into(),
        procedures: vec![parent, child],
        ..Default::default()
    })
    .unwrap();
    assert_eq!(vm.invoke(0, vec![]).unwrap(), DmValue::Number(10.0));
    assert!(
        vm.world()
            .iter_entities()
            .all(|entity| !entity.contains::<rustydream_ecs::MirFiber>())
    );
    assert_eq!(vm.scheduler_tick(), 0);
}

#[test]
fn disable_waitfor_procedure_detaches_at_sleep_and_resumes_after_delay() {
    let parent = Procedure {
        id: 0,
        name: "parent".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![ins(
                Some(0),
                Operation::Call {
                    target: CallTarget::Global(1),
                    arguments: CallArguments::None,
                },
            )],
            terminator: Terminator::Return { value: ValueId(0) },
            exception: None,
        }],
    };
    let child = Procedure {
        id: 1,
        name: "background".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![
                ins(
                    Some(0),
                    Operation::Constant {
                        value: ConstantValue::Number(2.0),
                    },
                ),
                ins(
                    Some(1),
                    Operation::Call {
                        target: CallTarget::Global(2),
                        arguments: CallArguments::Positional(vec![ValueId(0)]),
                    },
                ),
                ins(
                    Some(2),
                    Operation::Constant {
                        value: ConstantValue::Number(9.0),
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(2) },
            exception: None,
        }],
    };
    let sleep = Procedure {
        id: 2,
        name: "sleep".into(),
        argument_count: 1,
        parameters: vec![mir::ParameterMetadata {
            name: "Delay".into(),
            default: None,
        }],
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
                    value: ConstantValue::Null,
                },
                span: BytecodeSpan { start: 0, end: 0 },
            }],
            terminator: Terminator::Return { value: ValueId(0) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::new(mir::Module {
        procedure_attributes: [(1, 1 << 5)].into(),
        procedures: vec![parent, child, sleep],
        ..Default::default()
    })
    .unwrap();

    assert_eq!(vm.invoke(0, vec![]).unwrap(), DmValue::Null);
    let detached = vm
        .world()
        .iter_entities()
        .find(|entity| entity.contains::<rustydream_ecs::MirFiber>())
        .unwrap()
        .id();
    vm.run_ready();
    assert_eq!(vm.fiber_state(detached), Some(&FiberState::Ready));
    vm.run_ready();
    assert_eq!(vm.fiber_state(detached), Some(&FiberState::Ready));
    vm.run_ready();
    assert_eq!(vm.fiber_state(detached), None);
    assert!(vm.world().get_entity(detached).is_err());
}

#[test]
fn throw_uses_verified_exception_edge_and_uncaught_throw_is_typed() {
    let caught = Procedure {
        id: 0,
        name: "caught".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 1,
        entry: BlockId(0),
        blocks: vec![
            BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                instructions: vec![ins(
                    Some(0),
                    Operation::Constant {
                        value: ConstantValue::Number(13.0),
                    },
                )],
                terminator: Terminator::Throw { value: ValueId(0) },
                exception: Some(ExceptionEdge {
                    target: BlockId(1),
                    arguments: vec![],
                    exception_local: Some(0),
                }),
            },
            BasicBlock {
                id: BlockId(1),
                bytecode_offset: 1,
                parameters: vec![],
                instructions: vec![ins(
                    Some(1),
                    Operation::Load {
                        place: Place::Local(0),
                    },
                )],
                terminator: Terminator::Return { value: ValueId(1) },
                exception: None,
            },
        ],
    };
    let mut vm = EcsVm::new(mir::Module {
        procedures: vec![caught],
        ..Default::default()
    })
    .unwrap();
    vm.set_full_native_enabled(true);
    assert_eq!(vm.invoke(0, vec![]).unwrap(), DmValue::Number(13.0));

    let uncaught = Procedure {
        id: 0,
        name: "uncaught".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![ins(
                Some(0),
                Operation::Constant {
                    value: ConstantValue::Number(4.0),
                },
            )],
            terminator: Terminator::Throw { value: ValueId(0) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::new(mir::Module {
        procedures: vec![uncaught],
        ..Default::default()
    })
    .unwrap();
    vm.set_full_native_enabled(true);
    assert_eq!(
        vm.invoke(0, vec![]),
        Err(EcsVmError::UncaughtThrow(DmValue::Number(4.0)))
    );
}
