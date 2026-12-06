use bevy_ecs::prelude::*;
use rustydream_ecs::{DmIdentity, DmList, DmValue, EcsVm, EcsVmError, GeneratedRuntime};
use rustydream_ir::mir::{
    self, BasicBlock, BinaryOperation, BlockId, BytecodeSpan, CallArguments, CallTarget,
    ConstantValue, Instruction, OpenDreamOperand, Operation, ParameterMetadata, Place, Procedure,
    Terminator, UnaryOperation, ValueId, ValueType,
};

fn ins(result: Option<(u32, ValueType)>, operation: Operation) -> Instruction {
    Instruction {
        result: result.as_ref().map(|(id, _)| ValueId(*id)),
        result_type: result.map(|(_, ty)| ty),
        operation,
        span: BytecodeSpan { start: 0, end: 1 },
    }
}

#[test]
fn dereference_index_reads_one_based_unicode_text_characters() {
    let procedure = Procedure {
        id: 0,
        name: "text_index".into(),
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
                    Some((0, ValueType::String)),
                    Operation::Constant {
                        value: ConstantValue::String(0),
                    },
                ),
                ins(
                    Some((1, ValueType::Number)),
                    Operation::Constant {
                        value: ConstantValue::Number(2.0),
                    },
                ),
                ins(
                    Some((2, ValueType::Tuple(vec![ValueType::Dynamic]))),
                    Operation::OpenDream {
                        opcode: 0x69,
                        operands: vec![],
                        inputs: vec![ValueId(0), ValueId(1)],
                        output_count: 1,
                    },
                ),
                ins(
                    Some((3, ValueType::Dynamic)),
                    Operation::TupleElement {
                        tuple: ValueId(2),
                        index: 0,
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(3) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::new(mir::Module {
        procedures: vec![procedure],
        strings: vec!["Aé,".into()],
        ..Default::default()
    })
    .unwrap();
    assert_eq!(vm.invoke(0, vec![]).unwrap(), DmValue::String("é".into()));
}

#[test]
fn length_of_a_non_collection_dm_value_is_zero() {
    let procedure = Procedure {
        id: 0,
        name: "datum_length".into(),
        argument_count: 1,
        parameters: vec![ParameterMetadata {
            name: "listener".into(),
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
                    Some((0, ValueType::Dynamic)),
                    Operation::Load {
                        place: Place::Argument(0),
                    },
                ),
                ins(
                    Some((1, ValueType::Number)),
                    Operation::Unary {
                        operation: rustydream_ir::mir::UnaryOperation::Length,
                        value: ValueId(0),
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(1) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::new(mir::Module {
        procedures: vec![procedure],
        ..Default::default()
    })
    .unwrap();
    assert_eq!(
        vm.invoke(0, vec![DmValue::TypePath("/datum/listener".into())])
            .unwrap(),
        DmValue::Number(0.0)
    );
}

#[test]
fn unary_numeric_opcode_coerces_non_numbers_to_zero() {
    let procedure = Procedure {
        id: 0,
        name: "negate_text".into(),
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
                    Some((0, ValueType::String)),
                    Operation::Constant {
                        value: ConstantValue::String(0),
                    },
                ),
                ins(
                    Some((1, ValueType::Number)),
                    Operation::Unary {
                        operation: rustydream_ir::mir::UnaryOperation::Negate,
                        value: ValueId(0),
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(1) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::new(mir::Module {
        procedures: vec![procedure],
        strings: vec!["not a number".into()],
        ..Default::default()
    })
    .unwrap();
    assert_eq!(vm.invoke(0, vec![]).unwrap(), DmValue::Number(-0.0));
}

#[test]
fn bytecode_dereference_of_a_deleted_datum_is_null() {
    let tuple = ValueType::Tuple(vec![ValueType::Dynamic]);
    let procedure = Procedure {
        id: 0,
        name: "dereference_deleted_argument".into(),
        argument_count: 1,
        parameters: vec![ParameterMetadata {
            name: "datum".into(),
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
                    Some((0, tuple.clone())),
                    Operation::OpenDream {
                        opcode: 0x86,
                        operands: vec![
                            OpenDreamOperand::Reference {
                                kind: 8,
                                payload: Some(0),
                            },
                            OpenDreamOperand::String(0),
                        ],
                        inputs: vec![],
                        output_count: 1,
                    },
                ),
                ins(
                    Some((1, ValueType::Dynamic)),
                    Operation::TupleElement {
                        tuple: ValueId(0),
                        index: 0,
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(1) },
            exception: None,
        }],
    };
    let is_type = Procedure {
        id: 1,
        name: "is_deleted_argument_type".into(),
        argument_count: 1,
        parameters: vec![ParameterMetadata {
            name: "datum".into(),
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
                    Some((0, ValueType::Dynamic)),
                    Operation::Load {
                        place: Place::Argument(0),
                    },
                ),
                ins(
                    Some((1, tuple.clone())),
                    Operation::OpenDream {
                        opcode: 0x95,
                        operands: vec![OpenDreamOperand::Type(0)],
                        inputs: vec![ValueId(0)],
                        output_count: 1,
                    },
                ),
                ins(
                    Some((2, ValueType::Dynamic)),
                    Operation::TupleElement {
                        tuple: ValueId(1),
                        index: 0,
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(2) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::new(mir::Module {
        procedures: vec![procedure, is_type],
        strings: vec!["anything".into()],
        type_count: 1,
        ..Default::default()
    })
    .unwrap();
    let datum = vm.world_mut().spawn(DmIdentity { type_id: 0 }).id();
    assert!(vm.world_mut().despawn(datum));

    assert_eq!(
        vm.invoke(0, vec![DmValue::Entity(datum)]).unwrap(),
        DmValue::Null
    );
    assert_eq!(
        vm.invoke(1, vec![DmValue::Entity(datum)]).unwrap(),
        DmValue::Number(0.0)
    );
}

#[test]
fn associative_enumerator_assigns_key_then_associated_value() {
    let procedure = Procedure {
        id: 0,
        name: "enumerate_assoc".into(),
        argument_count: 1,
        parameters: vec![ParameterMetadata {
            name: "items".into(),
            default: None,
        }],
        local_count: 2,
        entry: BlockId(0),
        blocks: vec![
            BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                instructions: vec![
                    ins(
                        Some((0, ValueType::Dynamic)),
                        Operation::Load {
                            place: Place::Argument(0),
                        },
                    ),
                    ins(
                        None,
                        Operation::OpenDream {
                            opcode: 0x3a,
                            operands: vec![OpenDreamOperand::Enumerator(0)],
                            inputs: vec![ValueId(0)],
                            output_count: 0,
                        },
                    ),
                ],
                terminator: Terminator::OpenDreamBranch {
                    opcode: 0x43,
                    operands: vec![
                        OpenDreamOperand::Enumerator(0),
                        OpenDreamOperand::Reference {
                            kind: 9,
                            payload: Some(1),
                        },
                        OpenDreamOperand::Reference {
                            kind: 9,
                            payload: Some(0),
                        },
                    ],
                    inputs: vec![],
                    condition: None,
                    fallthrough: BlockId(1),
                    fallthrough_arguments: vec![],
                    target: BlockId(2),
                    target_arguments: vec![],
                },
                exception: None,
            },
            BasicBlock {
                id: BlockId(1),
                bytecode_offset: 1,
                parameters: vec![],
                instructions: vec![
                    ins(
                        Some((1, ValueType::Dynamic)),
                        Operation::Load {
                            place: Place::Local(0),
                        },
                    ),
                    ins(
                        Some((2, ValueType::Dynamic)),
                        Operation::Load {
                            place: Place::Local(1),
                        },
                    ),
                    ins(
                        Some((3, ValueType::Dynamic)),
                        Operation::CreateList {
                            values: vec![ValueId(1), ValueId(2)],
                        },
                    ),
                ],
                terminator: Terminator::Return { value: ValueId(3) },
                exception: None,
            },
            BasicBlock {
                id: BlockId(2),
                bytecode_offset: 2,
                parameters: vec![],
                instructions: vec![ins(
                    Some((4, ValueType::Null)),
                    Operation::Constant {
                        value: ConstantValue::Null,
                    },
                )],
                terminator: Terminator::Return { value: ValueId(4) },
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
    // CHOMP's material registry is created as `list()` and becomes
    // associative through indexed assignment.  Its Rust value therefore
    // retains the ordinary List tag and must still enumerate key/value pairs.
    let items = DmValue::list(vec![]);
    let DmValue::List(list) = &items else {
        unreachable!();
    };
    list.set(DmValue::String("material-id".into()), DmValue::Number(42.0))
        .unwrap();
    let result = vm.invoke(0, vec![items]).unwrap();
    let DmValue::List(result) = result else {
        panic!("expected list result, got {result:?}");
    };
    assert_eq!(
        result.values(),
        vec![DmValue::String("material-id".into()), DmValue::Number(42.0)]
    );
}

#[test]
fn arglist_honors_associations_added_to_an_ordinary_list() {
    let caller = Procedure {
        id: 0,
        name: "caller".into(),
        argument_count: 1,
        parameters: vec![ParameterMetadata {
            name: "dynamic_args".into(),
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
                    Some((0, ValueType::Dynamic)),
                    Operation::Load {
                        place: Place::Argument(0),
                    },
                ),
                ins(
                    Some((1, ValueType::Number)),
                    Operation::Constant {
                        value: ConstantValue::Number(2.0),
                    },
                ),
                ins(
                    Some((2, ValueType::Dynamic)),
                    Operation::Call {
                        target: CallTarget::Virtual {
                            receiver: ValueId(0),
                            name: 0,
                        },
                        arguments: CallArguments::Positional(vec![ValueId(1)]),
                    },
                ),
                ins(
                    Some((3, ValueType::Dynamic)),
                    Operation::Call {
                        target: CallTarget::Global(1),
                        arguments: CallArguments::ArgList(ValueId(2)),
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(3) },
            exception: None,
        }],
    };
    let target = Procedure {
        id: 1,
        name: "target".into(),
        argument_count: 2,
        parameters: vec![
            ParameterMetadata {
                name: "first".into(),
                default: None,
            },
            ParameterMetadata {
                name: "second".into(),
                default: None,
            },
        ],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![ins(
                Some((0, ValueType::Dynamic)),
                Operation::Load {
                    place: Place::Argument(1),
                },
            )],
            terminator: Terminator::Return { value: ValueId(0) },
            exception: None,
        }],
    };
    let arguments = DmValue::list(vec![DmValue::Number(99.0)]);
    let DmValue::List(list) = &arguments else {
        unreachable!()
    };
    list.set(DmValue::String("second".into()), DmValue::Number(22.0))
        .unwrap();
    list.set(DmValue::String("first".into()), DmValue::Number(11.0))
        .unwrap();
    let mut vm = EcsVm::new(mir::Module {
        procedures: vec![caller, target],
        strings: vec!["Copy".into()],
        ..Default::default()
    })
    .unwrap();
    assert_eq!(
        vm.invoke(0, vec![arguments]).unwrap(),
        DmValue::Number(22.0)
    );
}

struct WorldEnumerationRuntime;

impl GeneratedRuntime for WorldEnumerationRuntime {
    fn initialize_entity(
        &self,
        _world: &mut World,
        _entity: Entity,
        type_id: u32,
    ) -> Result<(), EcsVmError> {
        (type_id <= 3)
            .then_some(())
            .ok_or(EcsVmError::UnknownType(type_id))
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
        type_id == expected || (expected == 0 && type_id == 2)
    }

    fn resolve_type_query(
        &self,
        query: &rustydream_native_core::TypeQuery,
    ) -> rustydream_native_core::ResolvedTypeQuery {
        use rustydream_native_core::{ResolvedTypeQuery, TypeQuery};
        match query {
            TypeQuery::Path(path) if path == "/atom" => ResolvedTypeQuery::Type(0),
            TypeQuery::Path(path) if path == "/world" => ResolvedTypeQuery::Type(1),
            TypeQuery::Type(id) | TypeQuery::Object(id) => ResolvedTypeQuery::Type(*id),
            TypeQuery::Path(_) => ResolvedTypeQuery::Ignored,
        }
    }

    fn transition_entity(
        &self,
        _world: &mut World,
        _entity: Entity,
        _from: u32,
        _to: u32,
    ) -> Result<(), EcsVmError> {
        Ok(())
    }
}

#[test]
fn world_list_enumerator_snapshots_live_atoms_only() {
    let procedure = Procedure {
        id: 0,
        name: "enumerate_world".into(),
        argument_count: 1,
        parameters: vec![ParameterMetadata {
            name: "world".into(),
            default: None,
        }],
        local_count: 1,
        entry: BlockId(0),
        blocks: vec![
            BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                instructions: vec![
                    ins(
                        Some((0, ValueType::Dynamic)),
                        Operation::Load {
                            place: Place::Argument(0),
                        },
                    ),
                    ins(
                        None,
                        Operation::OpenDream {
                            opcode: 0x3a,
                            operands: vec![OpenDreamOperand::Enumerator(0)],
                            inputs: vec![ValueId(0)],
                            output_count: 0,
                        },
                    ),
                ],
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
                    fallthrough: BlockId(1),
                    fallthrough_arguments: vec![],
                    target: BlockId(2),
                    target_arguments: vec![],
                },
                exception: None,
            },
            BasicBlock {
                id: BlockId(1),
                bytecode_offset: 1,
                parameters: vec![],
                instructions: vec![ins(
                    Some((1, ValueType::Dynamic)),
                    Operation::Load {
                        place: Place::Local(0),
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
                    Some((2, ValueType::Null)),
                    Operation::Constant {
                        value: ConstantValue::Null,
                    },
                )],
                terminator: Terminator::Return { value: ValueId(2) },
                exception: None,
            },
        ],
    };
    let mut vm = EcsVm::with_runtime(
        mir::Module {
            procedures: vec![procedure],
            type_count: 4,
            ..Default::default()
        },
        WorldEnumerationRuntime,
    )
    .unwrap();
    let world = vm.allocate(1).unwrap();
    let atom = vm.allocate(2).unwrap();
    vm.allocate(3).unwrap();

    assert_eq!(
        vm.invoke(0, vec![DmValue::Entity(world)]).unwrap(),
        DmValue::Entity(atom)
    );

    let container = vm.allocate(2).unwrap();
    let child = vm.allocate(2).unwrap();
    vm.store_field(child, "loc", DmValue::Entity(container))
        .unwrap();
    assert_eq!(
        vm.invoke(0, vec![DmValue::Entity(container)]).unwrap(),
        DmValue::Entity(child)
    );
}

#[test]
fn nested_calls_share_one_instruction_fuel_budget() {
    let procedure = Procedure {
        id: 0,
        name: "recursive".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![ins(
                Some((0, ValueType::Dynamic)),
                Operation::Call {
                    target: CallTarget::Global(0),
                    arguments: CallArguments::None,
                },
            )],
            terminator: Terminator::Return { value: ValueId(0) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::new(mir::Module {
        procedures: vec![procedure],
        ..Default::default()
    })
    .unwrap();
    vm.set_instruction_budget(12);
    assert_eq!(vm.invoke(0, vec![]), Err(EcsVmError::BudgetExhausted));
}

#[test]
fn cranelift_entry_obeys_the_root_instruction_budget() {
    let procedure = Procedure {
        id: 77,
        name: "native_constant".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            exception: None,
            instructions: vec![ins(
                Some((0, ValueType::Number)),
                Operation::Constant {
                    value: ConstantValue::Number(42.0),
                },
            )],
            terminator: Terminator::Return { value: ValueId(0) },
        }],
    };
    let mut vm = EcsVm::new(mir::Module {
        procedures: vec![procedure],
        ..Default::default()
    })
    .unwrap();
    assert_eq!(vm.native_compiled_count(), 1);
    vm.set_instruction_budget(0);
    assert_eq!(vm.invoke(77, vec![]), Err(EcsVmError::BudgetExhausted));
    vm.set_instruction_budget(1);
    assert_eq!(vm.invoke(77, vec![]), Ok(DmValue::Number(42.0)));
}

#[test]
fn native_root_execution_is_visible_to_instruction_profiling() {
    let procedure = Procedure {
        id: 76,
        name: "profiled_native_constant".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            exception: None,
            instructions: vec![ins(
                Some((0, ValueType::Number)),
                Operation::Constant {
                    value: ConstantValue::Number(42.0),
                },
            )],
            terminator: Terminator::Return { value: ValueId(0) },
        }],
    };
    let mut vm = EcsVm::new(mir::Module {
        procedures: vec![procedure],
        ..Default::default()
    })
    .unwrap();
    vm.set_profile_interval(Some(1));

    assert_eq!(vm.invoke(76, vec![]), Ok(DmValue::Number(42.0)));
    assert_eq!(
        vm.execution_profile(),
        vec![(76, "profiled_native_constant".into(), 1, 1)]
    );
    assert_eq!(vm.execution_location_profile()[0].6, 1);
}

#[test]
fn native_root_obeys_the_execution_deadline_before_entering_host_code() {
    let procedure = Procedure {
        id: 75,
        name: "deadline_native_constant".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            exception: None,
            instructions: vec![ins(
                Some((0, ValueType::Number)),
                Operation::Constant {
                    value: ConstantValue::Number(42.0),
                },
            )],
            terminator: Terminator::Return { value: ValueId(0) },
        }],
    };
    let mut vm = EcsVm::new(mir::Module {
        procedures: vec![procedure],
        ..Default::default()
    })
    .unwrap();
    vm.set_execution_timeout(Some(std::time::Duration::ZERO));

    assert!(matches!(
        vm.invoke(75, vec![]),
        Err(EcsVmError::Unsupported(message))
            if message.contains("execution deadline exceeded at procedure 75")
    ));
}

#[test]
fn nested_native_execution_is_charged_to_the_callee_profile() {
    let caller = Procedure {
        id: 0,
        name: "profile_caller".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            exception: None,
            instructions: vec![ins(
                Some((0, ValueType::Dynamic)),
                Operation::Call {
                    target: CallTarget::Global(1),
                    // Forwarding preserves the same zero-argument call at
                    // runtime while keeping this test on the dispatch path;
                    // the MIR optimizer intentionally folds `None` calls to
                    // constant-return procedures into their callers.
                    arguments: CallArguments::ForwardCurrent,
                },
            )],
            terminator: Terminator::Return { value: ValueId(0) },
        }],
    };
    let callee = Procedure {
        id: 1,
        name: "profile_native_callee".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            exception: None,
            instructions: vec![ins(
                Some((0, ValueType::Number)),
                Operation::Constant {
                    value: ConstantValue::Number(7.0),
                },
            )],
            terminator: Terminator::Return { value: ValueId(0) },
        }],
    };
    let mut vm = EcsVm::new(mir::Module {
        procedures: vec![caller, callee],
        ..Default::default()
    })
    .unwrap();
    vm.set_profile_interval(Some(1));

    assert_eq!(vm.invoke(0, vec![]), Ok(DmValue::Number(7.0)));
    let profile = vm.execution_profile();
    assert!(profile.iter().any(|row| row.0 == 0 && row.2 == 1));
    assert!(profile.iter().any(|row| row.0 == 1 && row.2 == 1));
}

#[test]
fn native_entry_region_deoptimizes_into_exact_mir_instruction() {
    let procedure = Procedure {
        id: 78,
        name: "native_region".into(),
        argument_count: 1,
        parameters: vec![ParameterMetadata {
            name: "value".into(),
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
                    Some((0, ValueType::Number)),
                    Operation::Load {
                        place: Place::Argument(0),
                    },
                ),
                ins(
                    Some((1, ValueType::Number)),
                    Operation::Constant {
                        value: ConstantValue::Number(2.0),
                    },
                ),
                ins(
                    Some((2, ValueType::Number)),
                    Operation::Binary {
                        operation: BinaryOperation::Multiply,
                        lhs: ValueId(0),
                        rhs: ValueId(1),
                    },
                ),
                ins(
                    Some((3, ValueType::Number)),
                    Operation::Unary {
                        operation: UnaryOperation::Negate,
                        value: ValueId(2),
                    },
                ),
                ins(
                    None,
                    Operation::Store {
                        place: Place::Global(0),
                        value: ValueId(3),
                    },
                ),
                ins(
                    Some((4, ValueType::Number)),
                    Operation::Constant {
                        value: ConstantValue::Number(1.0),
                    },
                ),
                ins(
                    Some((5, ValueType::Number)),
                    Operation::Binary {
                        operation: BinaryOperation::Add,
                        lhs: ValueId(3),
                        rhs: ValueId(4),
                    },
                ),
                ins(
                    Some((6, ValueType::Number)),
                    Operation::Unary {
                        operation: UnaryOperation::Negate,
                        value: ValueId(5),
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(6) },
        }],
    };
    let mut vm = EcsVm::new(mir::Module {
        global_count: 1,
        procedures: vec![procedure],
        ..Default::default()
    })
    .unwrap();
    assert_eq!(vm.native_compiled_count(), 1);
    assert_eq!(vm.native_region_count(), 2);
    assert_eq!(
        vm.invoke(78, vec![DmValue::Number(5.0)]),
        Ok(DmValue::Number(9.0))
    );
    assert_eq!(vm.load_global(0), Ok(DmValue::Number(-10.0)));
}

#[test]
fn mixed_native_host_requests_preserve_list_identity_and_canonical_index_semantics() {
    let procedure = Procedure {
        id: 781,
        name: "mixed_list_requests".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            exception: None,
            instructions: vec![
                ins(
                    Some((0, ValueType::Dynamic)),
                    Operation::Load {
                        place: Place::Global(0),
                    },
                ),
                ins(
                    Some((1, ValueType::Number)),
                    Operation::Constant {
                        value: ConstantValue::Number(1.0),
                    },
                ),
                ins(
                    Some((2, ValueType::Number)),
                    Operation::Constant {
                        value: ConstantValue::Number(6.0),
                    },
                ),
                ins(
                    Some((3, ValueType::Number)),
                    Operation::Constant {
                        value: ConstantValue::Number(7.0),
                    },
                ),
                ins(
                    Some((4, ValueType::Number)),
                    Operation::Binary {
                        operation: BinaryOperation::Multiply,
                        lhs: ValueId(2),
                        rhs: ValueId(3),
                    },
                ),
                ins(
                    None,
                    Operation::Store {
                        place: Place::Index {
                            collection: ValueId(0),
                            key: ValueId(1),
                        },
                        value: ValueId(4),
                    },
                ),
                ins(
                    Some((5, ValueType::Dynamic)),
                    Operation::Load {
                        place: Place::Global(0),
                    },
                ),
                ins(
                    Some((6, ValueType::Number)),
                    Operation::Constant {
                        value: ConstantValue::Number(1.0),
                    },
                ),
                ins(
                    Some((7, ValueType::Number)),
                    Operation::Constant {
                        value: ConstantValue::Number(2.0),
                    },
                ),
                ins(
                    Some((8, ValueType::Number)),
                    Operation::Constant {
                        value: ConstantValue::Number(3.0),
                    },
                ),
                ins(
                    Some((9, ValueType::Number)),
                    Operation::Binary {
                        operation: BinaryOperation::Add,
                        lhs: ValueId(7),
                        rhs: ValueId(8),
                    },
                ),
                ins(
                    Some((10, ValueType::Dynamic)),
                    Operation::Load {
                        place: Place::Index {
                            collection: ValueId(5),
                            key: ValueId(6),
                        },
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(10) },
        }],
    };
    let list = DmList::new(vec![DmValue::Number(0.0)]);
    let mut vm = EcsVm::new(mir::Module {
        global_count: 1,
        procedures: vec![procedure],
        ..Default::default()
    })
    .unwrap();
    vm.store_global(0, DmValue::List(list.clone())).unwrap();
    assert_eq!(vm.native_region_count(), 2);
    assert_eq!(vm.invoke(781, vec![]), Ok(DmValue::Number(42.0)));
    assert_eq!(list.values(), vec![DmValue::Number(42.0)]);
}

#[test]
fn guarded_native_divide_replays_zero_divisor_in_semantic_mir() {
    let procedure = Procedure {
        id: 79,
        name: "guarded_native_divide".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            exception: None,
            instructions: vec![
                ins(
                    Some((0, ValueType::Dynamic)),
                    Operation::Load {
                        place: Place::Global(0),
                    },
                ),
                ins(
                    Some((1, ValueType::Number)),
                    Operation::Constant {
                        value: ConstantValue::Number(7.0),
                    },
                ),
                ins(
                    Some((2, ValueType::Number)),
                    Operation::Constant {
                        value: ConstantValue::Number(0.0),
                    },
                ),
                ins(
                    Some((3, ValueType::Number)),
                    Operation::Binary {
                        operation: BinaryOperation::Divide,
                        lhs: ValueId(1),
                        rhs: ValueId(2),
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(3) },
        }],
    };
    let mut vm = EcsVm::new(mir::Module {
        global_count: 1,
        procedures: vec![procedure],
        ..Default::default()
    })
    .unwrap();
    assert_eq!(vm.native_region_count(), 1);
    assert!(matches!(
        vm.invoke(79, vec![]),
        Err(EcsVmError::Unsupported(message)) if message.contains("division by zero")
    ));
}

#[test]
fn nested_call_result_reenters_a_later_native_region() {
    let callee = Procedure {
        id: 81,
        name: "callee".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            exception: None,
            instructions: vec![
                ins(
                    Some((0, ValueType::Number)),
                    Operation::Constant {
                        value: ConstantValue::Number(20.0),
                    },
                ),
                ins(
                    None,
                    Operation::Store {
                        place: Place::Global(0),
                        value: ValueId(0),
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(0) },
        }],
    };
    let caller = Procedure {
        id: 80,
        name: "caller".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 1,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            exception: None,
            instructions: vec![
                ins(
                    Some((0, ValueType::Number)),
                    Operation::Call {
                        target: CallTarget::Global(81),
                        arguments: CallArguments::None,
                    },
                ),
                ins(
                    None,
                    Operation::Store {
                        place: Place::Local(0),
                        value: ValueId(0),
                    },
                ),
                ins(
                    Some((1, ValueType::Number)),
                    Operation::Load {
                        place: Place::Local(0),
                    },
                ),
                ins(
                    Some((2, ValueType::Number)),
                    Operation::Constant {
                        value: ConstantValue::Number(2.0),
                    },
                ),
                ins(
                    Some((3, ValueType::Number)),
                    Operation::Binary {
                        operation: BinaryOperation::Multiply,
                        lhs: ValueId(1),
                        rhs: ValueId(2),
                    },
                ),
                ins(
                    Some((4, ValueType::Number)),
                    Operation::Unary {
                        operation: UnaryOperation::Negate,
                        value: ValueId(3),
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(4) },
        }],
    };
    let mut vm = EcsVm::new(mir::Module {
        global_count: 1,
        procedures: vec![caller, callee],
        ..Default::default()
    })
    .unwrap();
    // The constant immediately after the call is also a valid singleton
    // interval; both sides of the semantic call boundary remain lowerable.
    assert_eq!(vm.native_region_count(), 2);
    assert_eq!(vm.invoke(80, vec![]), Ok(DmValue::Number(-40.0)));
}

#[test]
fn runtime_branch_reenters_native_successor_blocks() {
    let native_block = |id: u32, base: u32, value: f32| BasicBlock {
        id: BlockId(id),
        bytecode_offset: id,
        parameters: vec![],
        exception: None,
        instructions: vec![
            ins(
                Some((base, ValueType::Number)),
                Operation::Constant {
                    value: ConstantValue::Number(value),
                },
            ),
            ins(
                Some((base + 1, ValueType::Number)),
                Operation::Unary {
                    operation: UnaryOperation::Negate,
                    value: ValueId(base),
                },
            ),
            ins(
                Some((base + 2, ValueType::Number)),
                Operation::Unary {
                    operation: UnaryOperation::Abs,
                    value: ValueId(base + 1),
                },
            ),
        ],
        terminator: Terminator::Return {
            value: ValueId(base + 2),
        },
    };
    let procedure = Procedure {
        id: 82,
        name: "runtime_branch".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![
            BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                exception: None,
                instructions: vec![ins(
                    Some((0, ValueType::Dynamic)),
                    Operation::Load {
                        place: Place::Global(0),
                    },
                )],
                terminator: Terminator::Branch {
                    condition: ValueId(0),
                    when_true: BlockId(1),
                    true_arguments: vec![],
                    when_false: BlockId(2),
                    false_arguments: vec![],
                },
            },
            native_block(1, 10, 11.0),
            native_block(2, 20, 22.0),
        ],
    };
    let mut vm = EcsVm::new(mir::Module {
        global_count: 1,
        procedures: vec![procedure],
        ..Default::default()
    })
    .unwrap();
    assert_eq!(vm.native_region_count(), 2);
    assert_eq!(vm.invoke(82, vec![]), Ok(DmValue::Number(22.0)));
    vm.store_global(0, DmValue::Number(1.0)).unwrap();
    assert_eq!(vm.invoke(82, vec![]), Ok(DmValue::Number(11.0)));
}

#[test]
fn more_than_256_nested_calls_use_vm_owned_frames() {
    const CALL_COUNT: u32 = 300;
    let mut procedures = Vec::new();
    for id in 0..CALL_COUNT {
        procedures.push(Procedure {
            id,
            name: format!("call_{id}"),
            argument_count: 0,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                instructions: vec![ins(
                    Some((0, ValueType::Dynamic)),
                    Operation::Call {
                        target: CallTarget::Global(id + 1),
                        arguments: CallArguments::None,
                    },
                )],
                terminator: Terminator::Return { value: ValueId(0) },
                exception: None,
            }],
        });
    }
    procedures.push(Procedure {
        id: CALL_COUNT,
        name: "deepest".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![ins(
                Some((0, ValueType::Number)),
                Operation::Constant {
                    value: ConstantValue::Number(77.0),
                },
            )],
            terminator: Terminator::Return { value: ValueId(0) },
            exception: None,
        }],
    });

    let mut vm = EcsVm::new(mir::Module {
        procedures,
        ..Default::default()
    })
    .unwrap();
    assert_eq!(vm.invoke(0, vec![]).unwrap(), DmValue::Number(77.0));
}

#[test]
fn delete_object_opcode_despawns_its_entity() {
    let procedure = Procedure {
        id: 0,
        name: "delete_argument".into(),
        argument_count: 1,
        parameters: vec![ParameterMetadata {
            name: "target".into(),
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
                    Some((0, ValueType::Dynamic)),
                    Operation::Load {
                        place: Place::Argument(0),
                    },
                ),
                ins(
                    None,
                    Operation::OpenDream {
                        opcode: 0x20,
                        operands: vec![],
                        inputs: vec![ValueId(0)],
                        output_count: 0,
                    },
                ),
                ins(
                    Some((1, ValueType::Number)),
                    Operation::Constant {
                        value: ConstantValue::Number(99.0),
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(1) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::with_runtime(
        mir::Module {
            procedures: vec![procedure],
            ..Default::default()
        },
        ConstructorRuntime,
    )
    .unwrap();
    let entity = vm.allocate(1).unwrap();
    assert_eq!(
        vm.invoke(0, vec![DmValue::Entity(entity)]).unwrap(),
        DmValue::Number(99.0)
    );
    assert!(vm.world().get_entity(entity).is_err());

    let source = vm.allocate(1).unwrap();
    assert_eq!(
        vm.invoke_with_source(0, source, vec![DmValue::Entity(source)])
            .unwrap(),
        DmValue::Null
    );
}

struct DeletionLifecycleRuntime;

#[derive(Component)]
struct ReferenceField(DmValue);

struct ReferenceFieldRuntime;

impl GeneratedRuntime for ReferenceFieldRuntime {
    fn initialize_entity(
        &self,
        world: &mut World,
        entity: Entity,
        type_id: u32,
    ) -> Result<(), EcsVmError> {
        if type_id != 1 {
            return Err(EcsVmError::UnknownType(type_id));
        }
        world
            .entity_mut(entity)
            .insert(ReferenceField(DmValue::Null));
        Ok(())
    }

    fn load_field(&self, world: &World, entity: Entity, name: &str) -> Result<DmValue, EcsVmError> {
        (name == "reference")
            .then(|| {
                world
                    .get::<ReferenceField>(entity)
                    .map(|field| field.0.clone())
            })
            .flatten()
            .ok_or_else(|| EcsVmError::UnknownField(name.into()))
    }

    fn store_field(
        &self,
        world: &mut World,
        entity: Entity,
        name: &str,
        value: DmValue,
    ) -> Result<(), EcsVmError> {
        if name != "reference" {
            return Err(EcsVmError::UnknownField(name.into()));
        }
        world
            .get_mut::<ReferenceField>(entity)
            .ok_or(EcsVmError::InvalidEntity(entity))?
            .0 = value;
        Ok(())
    }

    fn is_subtype(&self, type_id: u32, expected: u32) -> bool {
        type_id == expected
    }

    fn transition_entity(
        &self,
        _world: &mut World,
        _entity: Entity,
        from: u32,
        to: u32,
    ) -> Result<(), EcsVmError> {
        (from == 1 && to == 1)
            .then_some(())
            .ok_or(EcsVmError::UnknownType(to))
    }
}

#[test]
fn persistent_field_reference_accounting_tracks_replacement_and_clear() {
    let mut vm = EcsVm::with_runtime(
        mir::Module {
            type_count: 2,
            global_count: 1,
            ..Default::default()
        },
        ReferenceFieldRuntime,
    )
    .unwrap();
    let holder = vm.allocate(1).unwrap();
    let first = vm.allocate(1).unwrap();
    let second = vm.allocate(1).unwrap();

    vm.store_field(holder, "reference", DmValue::Entity(first))
        .unwrap();
    assert_eq!(vm.persistent_field_reference_count(first), 1);
    vm.store_field(holder, "reference", DmValue::Entity(second))
        .unwrap();
    assert_eq!(vm.persistent_field_reference_count(first), 0);
    assert_eq!(vm.persistent_field_reference_count(second), 1);
    vm.store_field(holder, "reference", DmValue::Null).unwrap();
    assert_eq!(vm.persistent_field_reference_count(second), 0);

    vm.store_global(0, DmValue::Entity(first)).unwrap();
    assert_eq!(vm.persistent_field_reference_count(first), 1);
    vm.store_global(0, DmValue::Entity(second)).unwrap();
    assert_eq!(vm.persistent_field_reference_count(first), 0);
    assert_eq!(vm.persistent_field_reference_count(second), 1);
    vm.store_global(0, DmValue::Null).unwrap();
    assert_eq!(vm.persistent_field_reference_count(second), 0);
}

#[test]
fn mixed_native_host_requests_preserve_entity_identity_for_field_access() {
    let procedure = Procedure {
        id: 782,
        name: "mixed_field_requests".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            exception: None,
            instructions: vec![
                ins(
                    Some((0, ValueType::Dynamic)),
                    Operation::Load {
                        place: Place::Global(0),
                    },
                ),
                ins(
                    Some((1, ValueType::Number)),
                    Operation::Constant {
                        value: ConstantValue::Number(6.0),
                    },
                ),
                ins(
                    Some((2, ValueType::Number)),
                    Operation::Constant {
                        value: ConstantValue::Number(7.0),
                    },
                ),
                ins(
                    Some((3, ValueType::Number)),
                    Operation::Binary {
                        operation: BinaryOperation::Multiply,
                        lhs: ValueId(1),
                        rhs: ValueId(2),
                    },
                ),
                ins(
                    None,
                    Operation::Store {
                        place: Place::Field {
                            object: ValueId(0),
                            name: 0,
                        },
                        value: ValueId(3),
                    },
                ),
                ins(
                    Some((4, ValueType::Dynamic)),
                    Operation::Load {
                        place: Place::Global(0),
                    },
                ),
                ins(
                    Some((5, ValueType::Number)),
                    Operation::Constant {
                        value: ConstantValue::Number(1.0),
                    },
                ),
                ins(
                    Some((6, ValueType::Number)),
                    Operation::Constant {
                        value: ConstantValue::Number(2.0),
                    },
                ),
                ins(
                    Some((7, ValueType::Number)),
                    Operation::Binary {
                        operation: BinaryOperation::Add,
                        lhs: ValueId(5),
                        rhs: ValueId(6),
                    },
                ),
                ins(
                    Some((8, ValueType::Dynamic)),
                    Operation::Load {
                        place: Place::Field {
                            object: ValueId(4),
                            name: 0,
                        },
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(8) },
        }],
    };
    let mut vm = EcsVm::with_runtime(
        mir::Module {
            strings: vec!["reference".into()],
            type_count: 2,
            global_count: 1,
            procedures: vec![procedure],
            ..Default::default()
        },
        ReferenceFieldRuntime,
    )
    .unwrap();
    let holder = vm.allocate(1).unwrap();
    vm.store_global(0, DmValue::Entity(holder)).unwrap();
    assert_eq!(vm.native_region_count(), 2);
    assert_eq!(vm.invoke(782, vec![]), Ok(DmValue::Number(42.0)));
    assert_eq!(
        vm.load_field(holder, "reference"),
        Ok(DmValue::Number(42.0))
    );
}

#[test]
fn mixed_native_field_request_propagates_canonical_host_error() {
    let procedure = Procedure {
        id: 783,
        name: "mixed_field_error".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            exception: None,
            instructions: vec![
                ins(
                    Some((0, ValueType::Dynamic)),
                    Operation::Load {
                        place: Place::Global(0),
                    },
                ),
                ins(
                    Some((1, ValueType::Number)),
                    Operation::Constant {
                        value: ConstantValue::Number(1.0),
                    },
                ),
                ins(
                    Some((2, ValueType::Number)),
                    Operation::Unary {
                        operation: UnaryOperation::Negate,
                        value: ValueId(1),
                    },
                ),
                ins(
                    Some((3, ValueType::Dynamic)),
                    Operation::Load {
                        place: Place::Field {
                            object: ValueId(0),
                            name: 0,
                        },
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(3) },
        }],
    };
    let mut vm = EcsVm::with_runtime(
        mir::Module {
            strings: vec!["does_not_exist".into()],
            type_count: 2,
            global_count: 1,
            procedures: vec![procedure],
            ..Default::default()
        },
        ReferenceFieldRuntime,
    )
    .unwrap();
    let holder = vm.allocate(1).unwrap();
    vm.store_global(0, DmValue::Entity(holder)).unwrap();
    let result = vm.invoke(783, vec![]);
    assert!(
        matches!(&result, Err(EcsVmError::Unsupported(message)) if message.contains("unknown field `does_not_exist on <unknown type> (type 1, entity") && message.contains("call_stack=[783:mixed_field_error#BlockId(0):3]")),
        "expected canonical unknown-field error, got {result:?}"
    );
}

#[test]
fn refcount_native_traverses_live_nested_lists_without_a_world_scan() {
    let native_refcount = Procedure {
        id: 0,
        name: "refcount".into(),
        argument_count: 1,
        parameters: vec![ParameterMetadata {
            name: "value".into(),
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
            procedures: vec![native_refcount],
            type_count: 2,
            ..Default::default()
        },
        ReferenceFieldRuntime,
    )
    .unwrap();
    let holder = vm.allocate(1).unwrap();
    let target = vm.allocate(1).unwrap();
    let inner = DmList::new(vec![DmValue::Entity(target)]);
    let outer = DmList::new(vec![DmValue::List(inner.clone())]);

    vm.store_field(holder, "reference", DmValue::List(outer.clone()))
        .unwrap();
    assert_eq!(
        vm.invoke(0, vec![DmValue::Entity(target)]).unwrap(),
        DmValue::Number(1.0)
    );
    assert_eq!(
        vm.invoke(0, vec![DmValue::List(inner.clone())]).unwrap(),
        DmValue::Number(1.0)
    );

    inner.set(DmValue::Number(1.0), DmValue::Null).unwrap();
    assert_eq!(
        vm.invoke(0, vec![DmValue::Entity(target)]).unwrap(),
        DmValue::Number(0.0)
    );
    inner
        .set(DmValue::Number(1.0), DmValue::Entity(target))
        .unwrap();
    inner
        .set(DmValue::Number(2.0), DmValue::List(outer))
        .unwrap();
    assert_eq!(
        vm.invoke(0, vec![DmValue::Entity(target)]).unwrap(),
        DmValue::Number(1.0)
    );

    vm.store_field(holder, "reference", DmValue::Null).unwrap();
    assert_eq!(
        vm.invoke(0, vec![DmValue::Entity(target)]).unwrap(),
        DmValue::Number(0.0)
    );
}

#[test]
fn refcount_native_counts_caller_frame_roots_but_not_mir_temporaries() {
    let caller = Procedure {
        id: 0,
        name: "caller".into(),
        argument_count: 1,
        parameters: vec![ParameterMetadata {
            name: "value".into(),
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
                    Some((0, ValueType::Dynamic)),
                    Operation::Load {
                        place: Place::Argument(0),
                    },
                ),
                ins(
                    Some((1, ValueType::Dynamic)),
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
    let native_refcount = Procedure {
        id: 1,
        name: "refcount".into(),
        argument_count: 1,
        parameters: vec![ParameterMetadata {
            name: "value".into(),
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
            procedures: vec![caller, native_refcount],
            type_count: 2,
            ..Default::default()
        },
        ReferenceFieldRuntime,
    )
    .unwrap();
    let target = vm.allocate(1).unwrap();
    assert_eq!(
        vm.invoke(0, vec![DmValue::Entity(target)]).unwrap(),
        DmValue::Number(1.0)
    );
}

impl GeneratedRuntime for DeletionLifecycleRuntime {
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

    fn resolve_proc(&self, type_id: u32, name: &str, override_index: usize) -> Option<u32> {
        (type_id == 1 && name == "Del" && override_index == 0).then_some(1)
    }

    fn transition_entity(
        &self,
        _world: &mut World,
        _entity: Entity,
        _from: u32,
        _to: u32,
    ) -> Result<(), EcsVmError> {
        Ok(())
    }
}

#[test]
fn delete_object_runs_del_while_src_is_live_then_invalidates_it() {
    let delete = Procedure {
        id: 0,
        name: "delete_argument".into(),
        argument_count: 1,
        parameters: vec![ParameterMetadata {
            name: "target".into(),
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
                    Some((0, ValueType::Dynamic)),
                    Operation::Load {
                        place: Place::Argument(0),
                    },
                ),
                ins(
                    None,
                    Operation::OpenDream {
                        opcode: 0x20,
                        operands: vec![],
                        inputs: vec![ValueId(0)],
                        output_count: 0,
                    },
                ),
                ins(
                    Some((1, ValueType::Number)),
                    Operation::Constant {
                        value: ConstantValue::Number(99.0),
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(1) },
            exception: None,
        }],
    };
    let del = Procedure {
        id: 1,
        name: "Del".into(),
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
                    Some((0, ValueType::Number)),
                    Operation::Constant {
                        value: ConstantValue::Number(42.0),
                    },
                ),
                ins(
                    None,
                    Operation::Store {
                        place: Place::Global(0),
                        value: ValueId(0),
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(0) },
            exception: None,
        }],
    };
    let read = Procedure {
        id: 2,
        name: "read_global".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![ins(
                Some((0, ValueType::Dynamic)),
                Operation::Load {
                    place: Place::Global(0),
                },
            )],
            terminator: Terminator::Return { value: ValueId(0) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::with_runtime(
        mir::Module {
            procedures: vec![delete, del, read],
            global_count: 1,
            type_count: 2,
            ..Default::default()
        },
        DeletionLifecycleRuntime,
    )
    .unwrap();
    let entity = vm.allocate(1).unwrap();

    assert_eq!(
        vm.invoke(0, vec![DmValue::Entity(entity)]).unwrap(),
        DmValue::Number(99.0)
    );
    assert_eq!(vm.invoke(2, vec![]).unwrap(), DmValue::Number(42.0));
    assert!(vm.world().get_entity(entity).is_err());
}

struct ConstructorRuntime;

#[derive(Component)]
struct ConstructorPlane(DmValue);

struct NoInitializerConstructorRuntime;

impl GeneratedRuntime for ConstructorRuntime {
    fn initialize_entity(
        &self,
        world: &mut World,
        entity: Entity,
        type_id: u32,
    ) -> Result<(), EcsVmError> {
        if type_id != 1 {
            return Err(EcsVmError::UnknownType(type_id));
        }
        world
            .entity_mut(entity)
            .insert(ConstructorPlane(DmValue::Null));
        Ok(())
    }

    fn load_field(&self, world: &World, entity: Entity, name: &str) -> Result<DmValue, EcsVmError> {
        match name {
            "plane" => world
                .get::<ConstructorPlane>(entity)
                .map(|value| value.0.clone()),
            _ => None,
        }
        .ok_or_else(|| EcsVmError::UnknownField(name.into()))
    }

    fn store_field(
        &self,
        world: &mut World,
        entity: Entity,
        name: &str,
        value: DmValue,
    ) -> Result<(), EcsVmError> {
        match name {
            "plane" => world
                .get_mut::<ConstructorPlane>(entity)
                .map(|mut plane| plane.0 = value),
            _ => None,
        }
        .ok_or_else(|| EcsVmError::UnknownField(name.into()))
    }

    fn is_subtype(&self, type_id: u32, expected: u32) -> bool {
        type_id == expected
    }

    fn initializer(&self, type_id: u32) -> Option<u32> {
        (type_id == 1).then_some(1)
    }

    fn resolve_proc(&self, type_id: u32, name: &str, override_index: usize) -> Option<u32> {
        (type_id == 1 && name == "New" && override_index == 0).then_some(2)
    }

    fn transition_entity(
        &self,
        _world: &mut World,
        _entity: Entity,
        _from: u32,
        _to: u32,
    ) -> Result<(), EcsVmError> {
        Ok(())
    }
}

impl GeneratedRuntime for NoInitializerConstructorRuntime {
    fn initialize_entity(
        &self,
        world: &mut World,
        entity: Entity,
        type_id: u32,
    ) -> Result<(), EcsVmError> {
        ConstructorRuntime.initialize_entity(world, entity, type_id)
    }
    fn load_field(&self, world: &World, entity: Entity, name: &str) -> Result<DmValue, EcsVmError> {
        ConstructorRuntime.load_field(world, entity, name)
    }
    fn store_field(
        &self,
        world: &mut World,
        entity: Entity,
        name: &str,
        value: DmValue,
    ) -> Result<(), EcsVmError> {
        ConstructorRuntime.store_field(world, entity, name, value)
    }
    fn is_subtype(&self, type_id: u32, expected: u32) -> bool {
        type_id == expected
    }
    fn resolve_proc(&self, type_id: u32, name: &str, override_index: usize) -> Option<u32> {
        (type_id == 1 && name == "New" && override_index == 0).then_some(2)
    }
    fn transition_entity(
        &self,
        _: &mut World,
        _: Entity,
        _: u32,
        _: u32,
    ) -> Result<(), EcsVmError> {
        Ok(())
    }
}

#[test]
fn object_construction_resumes_initializer_then_new_without_recursive_execute() {
    let main = Procedure {
        id: 0,
        name: "construct".into(),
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
                    Some((0, ValueType::Null)),
                    Operation::Constant {
                        value: ConstantValue::Null,
                    },
                ),
                ins(
                    Some((1, ValueType::Type)),
                    Operation::Constant {
                        value: ConstantValue::Type(1),
                    },
                ),
                ins(
                    Some((2, ValueType::Tuple(vec![ValueType::Dynamic]))),
                    Operation::OpenDream {
                        opcode: 0x2e,
                        operands: vec![],
                        inputs: vec![ValueId(0), ValueId(1)],
                        output_count: 1,
                    },
                ),
                ins(
                    Some((3, ValueType::Dynamic)),
                    Operation::Load {
                        place: Place::Global(0),
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(3) },
            exception: None,
        }],
    };
    let initializer = Procedure {
        id: 1,
        name: "<init>".into(),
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
                    Some((0, ValueType::Number)),
                    Operation::Constant {
                        value: ConstantValue::Number(10.0),
                    },
                ),
                ins(
                    None,
                    Operation::Store {
                        place: Place::Global(0),
                        value: ValueId(0),
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(0) },
            exception: None,
        }],
    };
    let new_procedure = Procedure {
        id: 2,
        name: "New".into(),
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
                    Some((0, ValueType::Dynamic)),
                    Operation::Load {
                        place: Place::Global(0),
                    },
                ),
                ins(
                    Some((1, ValueType::Number)),
                    Operation::Constant {
                        value: ConstantValue::Number(5.0),
                    },
                ),
                ins(
                    Some((2, ValueType::Number)),
                    Operation::Binary {
                        operation: BinaryOperation::Add,
                        lhs: ValueId(0),
                        rhs: ValueId(1),
                    },
                ),
                ins(
                    None,
                    Operation::Store {
                        place: Place::Global(0),
                        value: ValueId(2),
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(2) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::with_runtime(
        mir::Module {
            procedures: vec![main, initializer, new_procedure],
            global_count: 1,
            type_count: 2,
            ..Default::default()
        },
        ConstructorRuntime,
    )
    .unwrap();
    vm.set_full_native_enabled(true);

    assert_eq!(vm.invoke(0, vec![]).unwrap(), DmValue::Number(15.0));
}

#[test]
fn object_construction_applies_inline_variable_overrides_before_initialization() {
    let main = Procedure {
        id: 0,
        name: "construct_with_override".into(),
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
                    Some((0, ValueType::String)),
                    Operation::Constant {
                        value: ConstantValue::String(0),
                    },
                ),
                ins(
                    Some((1, ValueType::Type)),
                    Operation::Constant {
                        value: ConstantValue::Type(1),
                    },
                ),
                ins(
                    Some((2, ValueType::Tuple(vec![ValueType::Dynamic]))),
                    Operation::OpenDream {
                        opcode: 0x2e,
                        operands: vec![
                            OpenDreamOperand::ArgumentType(0),
                            OpenDreamOperand::StackDelta(0),
                        ],
                        inputs: vec![ValueId(0), ValueId(1)],
                        output_count: 1,
                    },
                ),
                ins(
                    Some((3, ValueType::Dynamic)),
                    Operation::TupleElement {
                        tuple: ValueId(2),
                        index: 0,
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(3) },
            exception: None,
        }],
    };
    let native_stub = |id, name: &str| Procedure {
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
            strings: vec!["{\"plane\":11}".into()],
            procedures: vec![main, native_stub(1, "<init>"), native_stub(2, "New")],
            type_count: 2,
            ..Default::default()
        },
        ConstructorRuntime,
    )
    .unwrap();
    vm.set_full_native_enabled(true);
    let DmValue::Entity(entity) = vm.invoke(0, vec![]).unwrap() else {
        panic!("constructor did not return an entity")
    };
    assert_eq!(
        vm.load_field(entity, "plane").unwrap(),
        DmValue::Number(11.0)
    );
}

#[test]
fn constructed_value_is_not_published_until_new_returns() {
    let main = Procedure {
        id: 0,
        name: "construct-and-publish".into(),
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
                    Some((0, ValueType::Null)),
                    Operation::Constant {
                        value: ConstantValue::Null,
                    },
                ),
                ins(
                    Some((1, ValueType::Type)),
                    Operation::Constant {
                        value: ConstantValue::Type(1),
                    },
                ),
                ins(
                    Some((2, ValueType::Tuple(vec![ValueType::Dynamic]))),
                    Operation::OpenDream {
                        opcode: 0x2e,
                        operands: vec![],
                        inputs: vec![ValueId(0), ValueId(1)],
                        output_count: 1,
                    },
                ),
                ins(
                    Some((3, ValueType::Dynamic)),
                    Operation::TupleElement {
                        tuple: ValueId(2),
                        index: 0,
                    },
                ),
                ins(
                    None,
                    Operation::Store {
                        place: Place::Global(0),
                        value: ValueId(3),
                    },
                ),
                ins(
                    Some((4, ValueType::Dynamic)),
                    Operation::Load {
                        place: Place::Global(1),
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(4) },
            exception: None,
        }],
    };
    let new_procedure = Procedure {
        id: 2,
        name: "New".into(),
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
                    Some((0, ValueType::Dynamic)),
                    Operation::Load {
                        place: Place::Global(0),
                    },
                ),
                ins(
                    Some((1, ValueType::Number)),
                    Operation::Unary {
                        operation: rustydream_ir::mir::UnaryOperation::IsNull,
                        value: ValueId(0),
                    },
                ),
                ins(
                    None,
                    Operation::Store {
                        place: Place::Global(1),
                        value: ValueId(1),
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(1) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::with_runtime(
        mir::Module {
            procedures: vec![main, new_procedure],
            global_count: 2,
            type_count: 2,
            ..Default::default()
        },
        NoInitializerConstructorRuntime,
    )
    .unwrap();

    assert_eq!(vm.invoke(0, vec![]).unwrap(), DmValue::Number(1.0));
}

#[test]
fn combine_supports_integer_or_and_identity_preserving_list_union() {
    let procedure = Procedure {
        id: 0,
        name: "combine".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 1,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![
                ins(
                    Some((0, ValueType::Number)),
                    Operation::Constant {
                        value: ConstantValue::Number(2.0),
                    },
                ),
                ins(
                    None,
                    Operation::Store {
                        place: Place::Local(0),
                        value: ValueId(0),
                    },
                ),
                ins(
                    Some((1, ValueType::Number)),
                    Operation::Constant {
                        value: ConstantValue::Number(5.0),
                    },
                ),
                ins(
                    Some((2, ValueType::Tuple(vec![ValueType::Dynamic]))),
                    Operation::OpenDream {
                        opcode: 0x2d,
                        operands: vec![OpenDreamOperand::Reference {
                            kind: 9,
                            payload: Some(0),
                        }],
                        inputs: vec![ValueId(1)],
                        output_count: 1,
                    },
                ),
                ins(
                    Some((3, ValueType::Dynamic)),
                    Operation::TupleElement {
                        tuple: ValueId(2),
                        index: 0,
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(3) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::new(mir::Module {
        procedures: vec![procedure],
        ..Default::default()
    })
    .unwrap();
    assert_eq!(vm.invoke(0, vec![]).unwrap(), DmValue::Number(7.0));

    let value = DmValue::list(vec![DmValue::Number(1.0)]);
    let DmValue::List(list) = &value else {
        unreachable!()
    };
    let identity = list.identity();
    list.combine(&DmValue::list(vec![
        DmValue::Number(1.0),
        DmValue::Number(2.0),
    ]))
    .unwrap();
    assert_eq!(list.identity(), identity);
    assert_eq!(
        list.values(),
        vec![DmValue::Number(1.0), DmValue::Number(2.0)]
    );
}

#[test]
fn combine_can_assign_the_implicit_return_value() {
    let procedure = Procedure {
        id: 0,
        name: "combine_return".into(),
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
                    Some((0, ValueType::Number)),
                    Operation::Constant {
                        value: ConstantValue::Number(4.0),
                    },
                ),
                ins(
                    Some((1, ValueType::Tuple(vec![ValueType::Dynamic]))),
                    Operation::OpenDream {
                        opcode: 0x2d,
                        operands: vec![OpenDreamOperand::Reference {
                            kind: 2,
                            payload: None,
                        }],
                        inputs: vec![ValueId(0)],
                        output_count: 1,
                    },
                ),
                ins(
                    Some((2, ValueType::Dynamic)),
                    Operation::TupleElement {
                        tuple: ValueId(1),
                        index: 0,
                    },
                ),
                ins(
                    Some((3, ValueType::Number)),
                    Operation::Constant {
                        value: ConstantValue::Number(1.0),
                    },
                ),
                ins(
                    Some((4, ValueType::Tuple(vec![ValueType::Dynamic]))),
                    Operation::OpenDream {
                        opcode: 0x1f,
                        operands: vec![OpenDreamOperand::Reference {
                            kind: 2,
                            payload: None,
                        }],
                        inputs: vec![ValueId(3)],
                        output_count: 1,
                    },
                ),
                ins(
                    Some((5, ValueType::Dynamic)),
                    Operation::TupleElement {
                        tuple: ValueId(4),
                        index: 0,
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(5) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::new(mir::Module {
        procedures: vec![procedure],
        ..Default::default()
    })
    .unwrap();

    assert_eq!(vm.invoke(0, vec![]).unwrap(), DmValue::Number(3.0));
}

#[test]
fn bit_xor_reference_updates_and_returns_the_referenced_value() {
    let procedure = Procedure {
        id: 0,
        name: "xor_assign".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 1,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![
                ins(
                    Some((0, ValueType::Number)),
                    Operation::Constant {
                        value: ConstantValue::Number(6.0),
                    },
                ),
                ins(
                    None,
                    Operation::Store {
                        place: Place::Local(0),
                        value: ValueId(0),
                    },
                ),
                ins(
                    Some((1, ValueType::Number)),
                    Operation::Constant {
                        value: ConstantValue::Number(3.0),
                    },
                ),
                ins(
                    Some((2, ValueType::Tuple(vec![ValueType::Dynamic]))),
                    Operation::OpenDream {
                        opcode: 0x29,
                        operands: vec![OpenDreamOperand::Reference {
                            kind: 9,
                            payload: Some(0),
                        }],
                        inputs: vec![ValueId(1)],
                        output_count: 1,
                    },
                ),
                ins(
                    Some((3, ValueType::Dynamic)),
                    Operation::TupleElement {
                        tuple: ValueId(2),
                        index: 0,
                    },
                ),
                ins(
                    Some((4, ValueType::Dynamic)),
                    Operation::Load {
                        place: Place::Local(0),
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(4) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::new(mir::Module {
        procedures: vec![procedure],
        ..Default::default()
    })
    .unwrap();
    assert_eq!(vm.invoke(0, vec![]).unwrap(), DmValue::Number(5.0));
}

#[test]
fn bitand_intersects_lists_and_preserves_associated_values() {
    let procedure = Procedure {
        id: 0,
        name: "list_bitand".into(),
        argument_count: 2,
        parameters: vec![
            ParameterMetadata {
                name: "left".into(),
                default: None,
            },
            ParameterMetadata {
                name: "right".into(),
                default: None,
            },
        ],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![
                ins(
                    Some((0, ValueType::Dynamic)),
                    Operation::Load {
                        place: Place::Argument(0),
                    },
                ),
                ins(
                    Some((1, ValueType::Dynamic)),
                    Operation::Load {
                        place: Place::Argument(1),
                    },
                ),
                ins(
                    Some((2, ValueType::Tuple(vec![ValueType::Dynamic]))),
                    Operation::OpenDream {
                        opcode: 0x24,
                        operands: vec![],
                        inputs: vec![ValueId(0), ValueId(1)],
                        output_count: 1,
                    },
                ),
                ins(
                    Some((3, ValueType::Dynamic)),
                    Operation::TupleElement {
                        tuple: ValueId(2),
                        index: 0,
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(3) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::new(mir::Module {
        procedures: vec![procedure],
        ..Default::default()
    })
    .unwrap();
    vm.set_full_native_enabled(true);
    let left = DmValue::associative_list(vec![
        (DmValue::String("a".into()), DmValue::Number(10.0)),
        (DmValue::String("b".into()), DmValue::Number(20.0)),
    ]);
    let DmValue::List(result) = vm
        .invoke(0, vec![left, DmValue::String("b".into())])
        .unwrap()
    else {
        panic!("list intersection was not a list")
    };
    assert_eq!(result.values(), vec![DmValue::String("b".into())]);
    assert_eq!(
        result.get(&DmValue::String("b".into())),
        DmValue::Number(20.0)
    );
}

#[test]
fn indexed_remove_assignment_updates_the_list_entry_and_returns_the_result() {
    let procedure = Procedure {
        id: 0,
        name: "indexed_remove_assignment".into(),
        argument_count: 3,
        parameters: vec![
            ParameterMetadata {
                name: "list".into(),
                default: None,
            },
            ParameterMetadata {
                name: "key".into(),
                default: None,
            },
            ParameterMetadata {
                name: "rhs".into(),
                default: None,
            },
        ],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![
                ins(
                    Some((0, ValueType::Dynamic)),
                    Operation::Load {
                        place: Place::Argument(0),
                    },
                ),
                ins(
                    Some((1, ValueType::Dynamic)),
                    Operation::Load {
                        place: Place::Argument(1),
                    },
                ),
                ins(
                    Some((2, ValueType::Dynamic)),
                    Operation::Load {
                        place: Place::Argument(2),
                    },
                ),
                ins(
                    Some((3, ValueType::Tuple(vec![ValueType::Dynamic]))),
                    Operation::OpenDream {
                        opcode: 0x1f,
                        operands: vec![OpenDreamOperand::Reference {
                            kind: 7,
                            payload: None,
                        }],
                        inputs: vec![ValueId(0), ValueId(1), ValueId(2)],
                        output_count: 1,
                    },
                ),
                ins(
                    Some((4, ValueType::Dynamic)),
                    Operation::TupleElement {
                        tuple: ValueId(3),
                        index: 0,
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(4) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::new(mir::Module {
        procedures: vec![procedure],
        ..Default::default()
    })
    .unwrap();
    let collection = DmValue::associative_list(vec![(
        DmValue::String("score".into()),
        DmValue::Number(10.0),
    )]);
    assert_eq!(
        vm.invoke(
            0,
            vec![
                collection.clone(),
                DmValue::String("score".into()),
                DmValue::Number(3.0),
            ],
        )
        .unwrap(),
        DmValue::Number(7.0)
    );
    let DmValue::AssociativeList(list) = collection else {
        panic!("test collection was not associative")
    };
    assert_eq!(
        list.get(&DmValue::String("score".into())),
        DmValue::Number(7.0)
    );
}

#[test]
fn locate_resolves_live_reference_strings_and_honors_list_containment() {
    let procedure = Procedure {
        id: 0,
        name: "locate_reference".into(),
        argument_count: 2,
        parameters: vec![
            ParameterMetadata {
                name: "reference".into(),
                default: None,
            },
            ParameterMetadata {
                name: "container".into(),
                default: None,
            },
        ],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![
                ins(
                    Some((0, ValueType::Dynamic)),
                    Operation::Load {
                        place: Place::Argument(0),
                    },
                ),
                ins(
                    Some((1, ValueType::Dynamic)),
                    Operation::Load {
                        place: Place::Argument(1),
                    },
                ),
                ins(
                    Some((2, ValueType::Tuple(vec![ValueType::Dynamic]))),
                    Operation::OpenDream {
                        opcode: 0x4b,
                        operands: vec![],
                        inputs: vec![ValueId(0), ValueId(1)],
                        output_count: 1,
                    },
                ),
                ins(
                    Some((3, ValueType::Dynamic)),
                    Operation::TupleElement {
                        tuple: ValueId(2),
                        index: 0,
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
            type_count: 2,
            ..Default::default()
        },
        ConstructorRuntime,
    )
    .unwrap();
    let entity = vm.allocate(1).unwrap();
    let reference = DmValue::String(format!("0x{:x}", entity.to_bits()));
    assert_eq!(
        vm.invoke(
            0,
            vec![
                reference.clone(),
                DmValue::list(vec![DmValue::Entity(entity)])
            ]
        )
        .unwrap(),
        DmValue::Entity(entity)
    );
    assert_eq!(
        vm.invoke(0, vec![reference, DmValue::list(vec![])])
            .unwrap(),
        DmValue::Null
    );
}

#[test]
fn type_enumerator_snapshots_live_instances_of_the_requested_type() {
    let procedure = Procedure {
        id: 0,
        name: "enumerate_type".into(),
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
                    ins(
                        Some((0, ValueType::Type)),
                        Operation::Constant {
                            value: ConstantValue::Type(3),
                        },
                    ),
                    ins(
                        None,
                        Operation::OpenDream {
                            opcode: 0x5d,
                            operands: vec![OpenDreamOperand::Enumerator(0)],
                            inputs: vec![ValueId(0)],
                            output_count: 0,
                        },
                    ),
                ],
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
                    fallthrough: BlockId(1),
                    fallthrough_arguments: vec![],
                    target: BlockId(2),
                    target_arguments: vec![],
                },
                exception: None,
            },
            BasicBlock {
                id: BlockId(1),
                bytecode_offset: 1,
                parameters: vec![],
                instructions: vec![ins(
                    Some((1, ValueType::Dynamic)),
                    Operation::Load {
                        place: Place::Local(0),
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
                    Some((2, ValueType::Null)),
                    Operation::Constant {
                        value: ConstantValue::Null,
                    },
                )],
                terminator: Terminator::Return { value: ValueId(2) },
                exception: None,
            },
        ],
    };
    let test_module = mir::Module {
        procedures: vec![procedure],
        type_count: 5,
        ..Default::default()
    };
    let mut interpreted = EcsVm::new(test_module.clone()).unwrap();
    let mut native = EcsVm::new(test_module).unwrap();
    native.set_full_native_enabled(true);
    native.set_profile_interval(Some(1));
    let interpreted_expected = interpreted
        .world_mut()
        .spawn(DmIdentity { type_id: 3 })
        .id();
    interpreted.world_mut().spawn(DmIdentity { type_id: 4 });
    let native_expected = native.world_mut().spawn(DmIdentity { type_id: 3 }).id();
    native.world_mut().spawn(DmIdentity { type_id: 4 });
    assert_eq!(
        interpreted.invoke(0, vec![]).unwrap(),
        DmValue::Entity(interpreted_expected)
    );
    assert_eq!(
        native.invoke(0, vec![]).unwrap(),
        DmValue::Entity(native_expected)
    );
    assert!(
        native
            .native_host_request_profile()
            .iter()
            .all(|(operation, _)| operation != "terminator:OpenDreamBranch:0x3b"),
        "enumerator advance must remain in the persistent native helper loop"
    );
}
