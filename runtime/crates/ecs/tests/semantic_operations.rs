use rustydream_ecs::{DmValue, EcsVm};
use rustydream_ir::mir::{
    self, BasicBlock, BlockId, BytecodeSpan, CallArguments, CallTarget, ConstantValue, Instruction,
    OpenDreamOperand, Operation, ParameterMetadata, Procedure, Terminator, ValueId, ValueType,
};

fn module(strings: Vec<String>, instructions: Vec<Instruction>, result: ValueId) -> mir::Module {
    mir::Module {
        strings,
        procedures: vec![Procedure {
            id: 0,
            name: "test".into(),
            argument_count: 0,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                instructions,
                terminator: Terminator::Return { value: result },
                exception: None,
            }],
        }],
        ..Default::default()
    }
}

fn instruction(id: u32, ty: ValueType, operation: Operation) -> Instruction {
    Instruction {
        result: Some(ValueId(id)),
        result_type: Some(ty),
        operation,
        span: BytecodeSpan {
            start: id,
            end: id + 1,
        },
    }
}

#[test]
fn full_native_services_globals_without_materializing_an_ecs_instruction_frame() {
    let mut test_module = module(
        vec![],
        vec![
            instruction(
                0,
                ValueType::Number,
                Operation::Constant {
                    value: ConstantValue::Number(42.0),
                },
            ),
            Instruction {
                result: None,
                result_type: None,
                operation: Operation::Store {
                    place: mir::Place::Global(0),
                    value: ValueId(0),
                },
                span: BytecodeSpan { start: 1, end: 2 },
            },
            instruction(
                1,
                ValueType::Number,
                Operation::Load {
                    place: mir::Place::Global(0),
                },
            ),
        ],
        ValueId(1),
    );
    test_module.global_count = 1;
    let mut interpreted = EcsVm::new(test_module.clone()).unwrap();
    let mut native = EcsVm::new(test_module).unwrap();
    native.set_full_native_enabled(true);
    native.set_profile_interval(Some(1));

    assert_eq!(native.invoke(0, vec![]), interpreted.invoke(0, vec![]));
    assert_eq!(native.load_global(0).unwrap(), DmValue::Number(42.0));
    assert_eq!(native.native_activation_counts(), (1, 0));
    assert!(
        native.native_host_request_profile().is_empty(),
        "direct global helpers must not enter the canonical instruction service path"
    );
    let intrinsics = native.native_intrinsic_profile();
    assert!(
        intrinsics
            .iter()
            .any(|(name, count)| { name == "direct_store_global" && *count == 1 })
    );
    assert!(
        intrinsics
            .iter()
            .any(|(name, count)| { name == "direct_load_global" && *count == 1 })
    );
    // Native accounting is intentionally safepoint-based: this straight-line
    // procedure enters native code once and performs no calls or backedges.
    assert_eq!(native.lifetime_instruction_counts(), (0, 1));
}

#[test]
fn full_native_index_load_and_store_use_resolved_abis() {
    let test_module = module(
        vec![],
        vec![
            instruction(
                0,
                ValueType::Dynamic,
                Operation::CreateList { values: vec![] },
            ),
            instruction(
                1,
                ValueType::Number,
                Operation::Constant {
                    value: ConstantValue::Number(1.0),
                },
            ),
            instruction(
                2,
                ValueType::Number,
                Operation::Constant {
                    value: ConstantValue::Number(73.0),
                },
            ),
            Instruction {
                result: None,
                result_type: None,
                operation: Operation::Store {
                    place: mir::Place::Index {
                        collection: ValueId(0),
                        key: ValueId(1),
                    },
                    value: ValueId(2),
                },
                span: BytecodeSpan { start: 3, end: 4 },
            },
            instruction(
                3,
                ValueType::Dynamic,
                Operation::Load {
                    place: mir::Place::Index {
                        collection: ValueId(0),
                        key: ValueId(1),
                    },
                },
            ),
        ],
        ValueId(3),
    );
    let mut interpreted = EcsVm::new(test_module.clone()).unwrap();
    let mut native = EcsVm::new(test_module).unwrap();
    native.set_full_native_enabled(true);
    native.set_profile_interval(Some(1));

    assert_eq!(native.invoke(0, vec![]), interpreted.invoke(0, vec![]));
    let intrinsics = native.native_intrinsic_profile();
    assert!(
        intrinsics
            .iter()
            .any(|(name, count)| { name == "direct_store_index" && *count == 1 })
    );
    assert!(
        intrinsics
            .iter()
            .any(|(name, count)| { name == "direct_load_index" && *count == 1 })
    );
}

#[test]
fn full_native_list_membership_uses_resolved_abi() {
    let test_module = module(
        vec![],
        vec![
            instruction(
                0,
                ValueType::Number,
                Operation::Constant {
                    value: ConstantValue::Number(7.0),
                },
            ),
            instruction(
                1,
                ValueType::Dynamic,
                Operation::CreateList {
                    values: vec![ValueId(0)],
                },
            ),
            instruction(
                2,
                ValueType::Tuple(vec![ValueType::Number]),
                Operation::OpenDream {
                    opcode: 0x36,
                    operands: vec![],
                    inputs: vec![ValueId(0), ValueId(1)],
                    output_count: 1,
                },
            ),
            instruction(
                3,
                ValueType::Number,
                Operation::TupleElement {
                    tuple: ValueId(2),
                    index: 0,
                },
            ),
            instruction(
                4,
                ValueType::Number,
                Operation::Unary {
                    operation: mir::UnaryOperation::Length,
                    value: ValueId(1),
                },
            ),
            instruction(
                5,
                ValueType::Number,
                Operation::Binary {
                    operation: mir::BinaryOperation::Add,
                    lhs: ValueId(3),
                    rhs: ValueId(4),
                },
            ),
        ],
        ValueId(5),
    );
    let mut interpreted = EcsVm::new(test_module.clone()).unwrap();
    let mut native = EcsVm::new(test_module).unwrap();
    native.set_full_native_enabled(true);
    native.set_profile_interval(Some(1));

    assert_eq!(native.invoke(0, vec![]), interpreted.invoke(0, vec![]));
    assert_eq!(native.invoke(0, vec![]).unwrap(), DmValue::Number(2.0));
    assert!(
        native
            .native_intrinsic_profile()
            .iter()
            .any(|(name, count)| name == "direct_list_contains" && *count == 2)
    );
    assert_eq!(
        native
            .native_intrinsic_profile()
            .iter()
            .filter(|(name, _)| name == "direct_create_list" || name == "ordinary_create_list")
            .map(|(_, count)| *count)
            .sum::<u64>(),
        2
    );
    assert!(
        native
            .native_intrinsic_profile()
            .iter()
            .any(|(name, count)| name == "direct_length" && *count == 2)
    );
}

#[test]
fn ordinary_effectful_list_procedure_allocates_no_continuation() {
    let test_module = module(
        vec![],
        vec![
            instruction(
                0,
                ValueType::Number,
                Operation::Constant {
                    value: ConstantValue::Number(7.0),
                },
            ),
            instruction(
                1,
                ValueType::Dynamic,
                Operation::CreateList {
                    values: vec![ValueId(0)],
                },
            ),
            instruction(
                2,
                ValueType::Number,
                Operation::Unary {
                    operation: mir::UnaryOperation::Length,
                    value: ValueId(1),
                },
            ),
        ],
        ValueId(2),
    );
    let mut interpreted = EcsVm::new(test_module.clone()).unwrap();
    let mut native = EcsVm::new(test_module).unwrap();
    native.set_full_native_enabled(true);
    native.set_profile_interval(Some(1));

    assert_eq!(native.invoke(0, vec![]), interpreted.invoke(0, vec![]));
    assert_eq!(native.native_activation_counts(), (1, 0));
    assert!(
        native
            .native_intrinsic_profile()
            .iter()
            .any(|(name, count)| name == "ordinary_create_list" && *count == 1)
    );
}

#[test]
fn ordinary_effectful_uncaught_error_uses_native_status_without_a_continuation() {
    use rustydream_ir::mir::Place;

    let test_module = module(
        vec![],
        vec![
            instruction(
                0,
                ValueType::Number,
                Operation::Constant {
                    value: ConstantValue::Number(7.0),
                },
            ),
            instruction(
                1,
                ValueType::Number,
                Operation::Constant {
                    value: ConstantValue::Number(1.0),
                },
            ),
            instruction(
                2,
                ValueType::Dynamic,
                Operation::Load {
                    place: Place::Index {
                        collection: ValueId(0),
                        key: ValueId(1),
                    },
                },
            ),
        ],
        ValueId(2),
    );
    let mut interpreted = EcsVm::new(test_module.clone()).unwrap();
    let mut native = EcsVm::new(test_module).unwrap();
    native.set_full_native_enabled(true);

    let expected = interpreted.invoke(0, vec![]).unwrap_err().to_string();
    let actual = native.invoke(0, vec![]).unwrap_err().to_string();
    assert!(expected.contains("expected a list reference"), "{expected}");
    assert!(actual.contains("expected a list reference"), "{actual}");
    assert_eq!(native.native_continuation_allocation_counts(), (0, 0));
}

#[test]
fn ordinary_effectful_locals_use_canonical_frame_without_a_continuation() {
    let mut test_module = module(
        vec![],
        vec![
            instruction(
                0,
                ValueType::Number,
                Operation::Constant {
                    value: ConstantValue::Number(7.0),
                },
            ),
            instruction(
                1,
                ValueType::Dynamic,
                Operation::CreateList {
                    values: vec![ValueId(0)],
                },
            ),
            Instruction {
                result: None,
                result_type: None,
                operation: Operation::Store {
                    place: mir::Place::Local(0),
                    value: ValueId(1),
                },
                span: BytecodeSpan { start: 2, end: 3 },
            },
            instruction(
                2,
                ValueType::Dynamic,
                Operation::Load {
                    place: mir::Place::Local(0),
                },
            ),
            instruction(
                3,
                ValueType::Number,
                Operation::Unary {
                    operation: mir::UnaryOperation::Length,
                    value: ValueId(2),
                },
            ),
        ],
        ValueId(3),
    );
    test_module.procedures[0].local_count = 1;
    let mut interpreted = EcsVm::new(test_module.clone()).unwrap();
    let mut native = EcsVm::new(test_module).unwrap();
    native.set_full_native_enabled(true);

    assert_eq!(native.invoke(0, vec![]), interpreted.invoke(0, vec![]));
    assert_eq!(native.native_activation_counts(), (1, 0));
}

#[test]
fn ordinary_effectful_cfg_uses_native_edges_without_a_continuation() {
    let mut test_module = mir::Module {
        global_count: 1,
        procedures: vec![Procedure {
            id: 0,
            name: "effectful_cfg".into(),
            argument_count: 0,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![
                BasicBlock {
                    id: BlockId(0),
                    bytecode_offset: 0,
                    parameters: vec![],
                    instructions: vec![
                        instruction(
                            0,
                            ValueType::Number,
                            Operation::Constant {
                                value: ConstantValue::Number(1.0),
                            },
                        ),
                        instruction(
                            1,
                            ValueType::Number,
                            Operation::Constant {
                                value: ConstantValue::Number(17.0),
                            },
                        ),
                        Instruction {
                            result: None,
                            result_type: None,
                            operation: Operation::Store {
                                place: mir::Place::Global(0),
                                value: ValueId(1),
                            },
                            span: BytecodeSpan { start: 2, end: 3 },
                        },
                    ],
                    terminator: Terminator::Branch {
                        condition: ValueId(0),
                        when_true: BlockId(1),
                        true_arguments: vec![ValueId(1)],
                        when_false: BlockId(2),
                        false_arguments: vec![ValueId(0)],
                    },
                    exception: None,
                },
                BasicBlock {
                    id: BlockId(1),
                    bytecode_offset: 3,
                    parameters: vec![mir::BlockParameter {
                        value: ValueId(2),
                        ty: ValueType::Number,
                    }],
                    instructions: vec![],
                    terminator: Terminator::Return { value: ValueId(2) },
                    exception: None,
                },
                BasicBlock {
                    id: BlockId(2),
                    bytecode_offset: 4,
                    parameters: vec![mir::BlockParameter {
                        value: ValueId(3),
                        ty: ValueType::Number,
                    }],
                    instructions: vec![],
                    terminator: Terminator::Return { value: ValueId(3) },
                    exception: None,
                },
            ],
        }],
        ..Default::default()
    };
    let mut interpreted = EcsVm::new(test_module.clone()).unwrap();
    let mut native = EcsVm::new(std::mem::take(&mut test_module)).unwrap();
    native.set_full_native_enabled(true);

    assert_eq!(native.invoke(0, vec![]), interpreted.invoke(0, vec![]));
    assert_eq!(native.native_activation_counts(), (1, 0));
    assert_eq!(native.load_global(0).unwrap(), DmValue::Number(17.0));
}

#[test]
fn ordinary_effectful_static_call_uses_the_native_stack_and_preserves_list_identity() {
    let mut caller = module(
        vec![],
        vec![
            instruction(
                0,
                ValueType::Number,
                Operation::Constant {
                    value: ConstantValue::Number(7.0),
                },
            ),
            instruction(
                1,
                ValueType::Dynamic,
                Operation::CreateList {
                    values: vec![ValueId(0)],
                },
            ),
            instruction(
                2,
                ValueType::Number,
                Operation::Call {
                    target: CallTarget::Global(1),
                    arguments: CallArguments::Positional(vec![ValueId(1)]),
                },
            ),
        ],
        ValueId(2),
    );
    caller.procedures[0].name = "caller".into();
    caller.procedures.push(Procedure {
        id: 1,
        name: "callee".into(),
        argument_count: 1,
        parameters: vec![ParameterMetadata {
            name: "value".into(),
            default: None,
        }],
        local_count: 1,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![
                instruction(
                    0,
                    ValueType::Dynamic,
                    Operation::Load {
                        place: mir::Place::Argument(0),
                    },
                ),
                Instruction {
                    result: None,
                    result_type: None,
                    operation: Operation::Store {
                        place: mir::Place::Local(0),
                        value: ValueId(0),
                    },
                    span: BytecodeSpan { start: 1, end: 2 },
                },
                instruction(
                    1,
                    ValueType::Dynamic,
                    Operation::Load {
                        place: mir::Place::Local(0),
                    },
                ),
                instruction(
                    2,
                    ValueType::Number,
                    Operation::Unary {
                        operation: mir::UnaryOperation::Length,
                        value: ValueId(1),
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(2) },
            exception: None,
        }],
    });
    let mut interpreted = EcsVm::new(caller.clone()).unwrap();
    let mut native = EcsVm::new(caller).unwrap();
    native.set_full_native_enabled(true);

    assert_eq!(native.invoke(0, vec![]), interpreted.invoke(0, vec![]));
    assert_eq!(native.native_activation_counts(), (1, 0));
}

#[test]
fn ordinary_effectful_recursive_call_uses_predeclared_native_scc() {
    let procedure = Procedure {
        id: 0,
        name: "factorial".into(),
        argument_count: 1,
        parameters: vec![ParameterMetadata {
            name: "n".into(),
            default: None,
        }],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![
            BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                instructions: vec![
                    instruction(
                        0,
                        ValueType::Number,
                        Operation::Load {
                            place: mir::Place::Argument(0),
                        },
                    ),
                    instruction(
                        1,
                        ValueType::Number,
                        Operation::Constant {
                            value: ConstantValue::Number(1.0),
                        },
                    ),
                    instruction(
                        2,
                        ValueType::Number,
                        Operation::Binary {
                            operation: mir::BinaryOperation::LessEqual,
                            lhs: ValueId(0),
                            rhs: ValueId(1),
                        },
                    ),
                ],
                terminator: Terminator::Branch {
                    condition: ValueId(2),
                    when_true: BlockId(1),
                    true_arguments: vec![ValueId(1)],
                    when_false: BlockId(2),
                    false_arguments: vec![ValueId(0), ValueId(1)],
                },
                exception: None,
            },
            BasicBlock {
                id: BlockId(1),
                bytecode_offset: 3,
                parameters: vec![mir::BlockParameter {
                    value: ValueId(3),
                    ty: ValueType::Number,
                }],
                instructions: vec![],
                terminator: Terminator::Return { value: ValueId(3) },
                exception: None,
            },
            BasicBlock {
                id: BlockId(2),
                bytecode_offset: 4,
                parameters: vec![
                    mir::BlockParameter {
                        value: ValueId(4),
                        ty: ValueType::Number,
                    },
                    mir::BlockParameter {
                        value: ValueId(5),
                        ty: ValueType::Number,
                    },
                ],
                instructions: vec![
                    instruction(
                        6,
                        ValueType::Number,
                        Operation::Binary {
                            operation: mir::BinaryOperation::Subtract,
                            lhs: ValueId(4),
                            rhs: ValueId(5),
                        },
                    ),
                    instruction(
                        7,
                        ValueType::Number,
                        Operation::Call {
                            target: CallTarget::Global(0),
                            arguments: CallArguments::Positional(vec![ValueId(6)]),
                        },
                    ),
                    instruction(
                        8,
                        ValueType::Number,
                        Operation::Binary {
                            operation: mir::BinaryOperation::Multiply,
                            lhs: ValueId(4),
                            rhs: ValueId(7),
                        },
                    ),
                    Instruction {
                        result: None,
                        result_type: None,
                        operation: Operation::Store {
                            place: mir::Place::Global(0),
                            value: ValueId(8),
                        },
                        span: BytecodeSpan { start: 7, end: 8 },
                    },
                ],
                terminator: Terminator::Return { value: ValueId(8) },
                exception: None,
            },
        ],
    };
    let test_module = mir::Module {
        global_count: 1,
        procedures: vec![procedure],
        ..Default::default()
    };
    let mut interpreted = EcsVm::new(test_module.clone()).unwrap();
    let mut native = EcsVm::new(test_module).unwrap();
    native.set_full_native_enabled(true);
    let arguments = vec![DmValue::Number(5.0)];

    assert_eq!(
        native.invoke(0, arguments.clone()),
        interpreted.invoke(0, arguments)
    );
    assert_eq!(native.native_activation_counts(), (1, 0));
    assert_eq!(native.load_global(0).unwrap(), DmValue::Number(120.0));
}

#[test]
fn ordinary_effectful_mutual_recursion_defines_the_complete_scc_before_linking() {
    fn parity(id: u32, callee: u32, base: f32, store: bool) -> Procedure {
        let mut recursive = vec![
            instruction(
                6,
                ValueType::Number,
                Operation::Binary {
                    operation: mir::BinaryOperation::Subtract,
                    lhs: ValueId(4),
                    rhs: ValueId(5),
                },
            ),
            instruction(
                7,
                ValueType::Number,
                Operation::Call {
                    target: CallTarget::Global(callee),
                    arguments: CallArguments::Positional(vec![ValueId(6)]),
                },
            ),
        ];
        if store {
            recursive.push(Instruction {
                result: None,
                result_type: None,
                operation: Operation::Store {
                    place: mir::Place::Global(0),
                    value: ValueId(7),
                },
                span: BytecodeSpan { start: 7, end: 8 },
            });
        }
        Procedure {
            id,
            name: format!("parity_{id}"),
            argument_count: 1,
            parameters: vec![ParameterMetadata {
                name: "n".into(),
                default: None,
            }],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![
                BasicBlock {
                    id: BlockId(0),
                    bytecode_offset: 0,
                    parameters: vec![],
                    instructions: vec![
                        instruction(
                            0,
                            ValueType::Number,
                            Operation::Load {
                                place: mir::Place::Argument(0),
                            },
                        ),
                        instruction(
                            1,
                            ValueType::Number,
                            Operation::Constant {
                                value: ConstantValue::Number(0.0),
                            },
                        ),
                        instruction(
                            2,
                            ValueType::Number,
                            Operation::Binary {
                                operation: mir::BinaryOperation::LessEqual,
                                lhs: ValueId(0),
                                rhs: ValueId(1),
                            },
                        ),
                        instruction(
                            3,
                            ValueType::Number,
                            Operation::Constant {
                                value: ConstantValue::Number(base),
                            },
                        ),
                    ],
                    terminator: Terminator::Branch {
                        condition: ValueId(2),
                        when_true: BlockId(1),
                        true_arguments: vec![ValueId(3)],
                        when_false: BlockId(2),
                        false_arguments: vec![ValueId(0), ValueId(3)],
                    },
                    exception: None,
                },
                BasicBlock {
                    id: BlockId(1),
                    bytecode_offset: 4,
                    parameters: vec![mir::BlockParameter {
                        value: ValueId(8),
                        ty: ValueType::Number,
                    }],
                    instructions: vec![],
                    terminator: Terminator::Return { value: ValueId(8) },
                    exception: None,
                },
                BasicBlock {
                    id: BlockId(2),
                    bytecode_offset: 5,
                    parameters: vec![
                        mir::BlockParameter {
                            value: ValueId(4),
                            ty: ValueType::Number,
                        },
                        mir::BlockParameter {
                            value: ValueId(5),
                            ty: ValueType::Number,
                        },
                    ],
                    instructions: recursive,
                    terminator: Terminator::Return { value: ValueId(7) },
                    exception: None,
                },
            ],
        }
    }
    let test_module = mir::Module {
        global_count: 1,
        procedures: vec![parity(0, 1, 1.0, true), parity(1, 0, 0.0, false)],
        ..Default::default()
    };
    let mut interpreted = EcsVm::new(test_module.clone()).unwrap();
    let mut native = EcsVm::new(test_module).unwrap();
    native.set_full_native_enabled(true);
    let arguments = vec![DmValue::Number(6.0)];

    let actual = native.invoke(0, arguments.clone());
    let expected = interpreted.invoke(0, arguments);
    assert_eq!(actual, expected);
    assert_eq!(native.native_activation_counts(), (1, 0));
    assert_eq!(native.load_global(0), interpreted.load_global(0));
}

#[test]
fn full_native_recovers_canonical_list_from_a_direct_local_load() {
    let mut test_module = module(
        vec![],
        vec![
            instruction(
                0,
                ValueType::Number,
                Operation::Constant {
                    value: ConstantValue::Number(7.0),
                },
            ),
            instruction(
                1,
                ValueType::Dynamic,
                Operation::CreateList {
                    values: vec![ValueId(0)],
                },
            ),
            Instruction {
                result: None,
                result_type: None,
                operation: Operation::Store {
                    place: mir::Place::Local(0),
                    value: ValueId(1),
                },
                span: BytecodeSpan { start: 2, end: 3 },
            },
            instruction(
                2,
                ValueType::Dynamic,
                Operation::Load {
                    place: mir::Place::Local(0),
                },
            ),
            instruction(
                3,
                ValueType::Dynamic,
                Operation::CreateList {
                    values: vec![ValueId(2)],
                },
            ),
        ],
        ValueId(3),
    );
    test_module.procedures[0].local_count = 1;
    let mut interpreted = EcsVm::new(test_module.clone()).unwrap();
    let mut native = EcsVm::new(test_module).unwrap();
    native.set_full_native_enabled(true);

    let DmValue::List(expected) = interpreted.invoke(0, vec![]).unwrap() else {
        panic!("interpreter changed outer list type");
    };
    let DmValue::List(actual) = native.invoke(0, vec![]).unwrap() else {
        panic!("native changed outer list type");
    };
    let expected_values = expected.values();
    let actual_values = actual.values();
    let [DmValue::List(expected_inner)] = expected_values.as_slice() else {
        panic!("interpreter changed nested list type");
    };
    let [DmValue::List(actual_inner)] = actual_values.as_slice() else {
        panic!("native changed nested list type");
    };
    assert_eq!(actual_inner.values(), expected_inner.values());
    assert_eq!(native.lifetime_instruction_counts().0, 0);
}

#[test]
fn create_list_preserves_source_order_and_reference_semantics() {
    let module = module(
        vec![],
        vec![
            instruction(
                0,
                ValueType::Number,
                Operation::Constant {
                    value: ConstantValue::Number(2.0),
                },
            ),
            instruction(
                1,
                ValueType::Number,
                Operation::Constant {
                    value: ConstantValue::Number(4.0),
                },
            ),
            instruction(
                2,
                ValueType::Dynamic,
                Operation::CreateList {
                    values: vec![ValueId(0), ValueId(1)],
                },
            ),
        ],
        ValueId(2),
    );
    let mut vm = EcsVm::new(module).unwrap();
    let DmValue::List(list) = vm.invoke(0, vec![]).unwrap() else {
        panic!()
    };
    assert_eq!(
        list.values(),
        vec![DmValue::Number(2.0), DmValue::Number(4.0)]
    );
}

#[test]
fn format_string_consumes_opendream_interpolation_markers() {
    let test_module = module(
        vec!["crew".into(), format!("Hello \u{ff00}; silent=\u{ff02}!")],
        vec![
            instruction(
                0,
                ValueType::String,
                Operation::Constant {
                    value: ConstantValue::String(0),
                },
            ),
            instruction(
                1,
                ValueType::Number,
                Operation::Constant {
                    value: ConstantValue::Number(9.0),
                },
            ),
            instruction(
                2,
                ValueType::String,
                Operation::FormatString {
                    template: 1,
                    values: vec![ValueId(0), ValueId(1)],
                },
            ),
        ],
        ValueId(2),
    );
    let mut interpreted = EcsVm::new(test_module.clone()).unwrap();
    let mut vm = EcsVm::new(test_module).unwrap();
    vm.set_full_native_enabled(true);
    assert_eq!(
        vm.invoke(0, vec![]).unwrap(),
        DmValue::String("Hello crew; silent=!".into())
    );
    assert_eq!(vm.invoke(0, vec![]), interpreted.invoke(0, vec![]));
    assert_eq!(vm.native_activation_counts(), (2, 0));
}

#[test]
fn binary_operations_apply_dm_null_and_string_coercion() {
    use rustydream_ir::mir::BinaryOperation;
    let module = module(
        vec!["count=".into()],
        vec![
            instruction(
                0,
                ValueType::String,
                Operation::Constant {
                    value: ConstantValue::String(0),
                },
            ),
            instruction(
                1,
                ValueType::Null,
                Operation::Constant {
                    value: ConstantValue::Null,
                },
            ),
            instruction(
                2,
                ValueType::Number,
                Operation::Constant {
                    value: ConstantValue::Number(4.0),
                },
            ),
            instruction(
                3,
                ValueType::Number,
                Operation::Binary {
                    operation: BinaryOperation::Add,
                    lhs: ValueId(1),
                    rhs: ValueId(2),
                },
            ),
            instruction(
                4,
                ValueType::String,
                Operation::Binary {
                    operation: BinaryOperation::Add,
                    lhs: ValueId(0),
                    rhs: ValueId(3),
                },
            ),
        ],
        ValueId(4),
    );
    let mut vm = EcsVm::new(module).unwrap();
    assert_eq!(
        vm.invoke(0, vec![]).unwrap(),
        DmValue::String("count=4".into())
    );
}

#[test]
fn bitwise_not_uses_dm_unsigned_24_bit_words() {
    use rustydream_ir::mir::UnaryOperation;
    let module = module(
        vec![],
        vec![
            instruction(
                0,
                ValueType::Number,
                Operation::Constant {
                    value: ConstantValue::Number(5.0),
                },
            ),
            instruction(
                1,
                ValueType::Number,
                Operation::Unary {
                    operation: UnaryOperation::BitNot,
                    value: ValueId(0),
                },
            ),
        ],
        ValueId(1),
    );
    let mut vm = EcsVm::new(module).unwrap();
    assert_eq!(vm.invoke(0, vec![]).unwrap(), DmValue::Number(16_777_210.0));
}

#[test]
fn full_native_driver_matches_mir_for_host_values_and_scalar_operations() {
    use rustydream_ir::mir::BinaryOperation;
    let test_module = module(
        vec![],
        vec![
            instruction(
                0,
                ValueType::Number,
                Operation::Constant {
                    value: ConstantValue::Number(2.0),
                },
            ),
            instruction(
                1,
                ValueType::Number,
                Operation::Constant {
                    value: ConstantValue::Number(5.0),
                },
            ),
            instruction(
                2,
                ValueType::Dynamic,
                Operation::CreateList {
                    values: vec![ValueId(0), ValueId(1)],
                },
            ),
            instruction(
                3,
                ValueType::Number,
                Operation::Binary {
                    operation: BinaryOperation::Multiply,
                    lhs: ValueId(0),
                    rhs: ValueId(1),
                },
            ),
        ],
        ValueId(3),
    );
    let mut interpreted = EcsVm::new(test_module.clone()).unwrap();
    let mut native = EcsVm::new(test_module).unwrap();
    native.set_full_native_enabled(true);

    assert_eq!(native.invoke(0, vec![]), interpreted.invoke(0, vec![]));
    let (mir_instructions, native_safepoints) = native.lifetime_instruction_counts();
    assert_eq!(mir_instructions, 0);
    assert_eq!(native_safepoints, 1);
    assert_eq!(native.native_handle_counts(), (0, 0));
}

#[test]
fn full_native_reads_and_returns_the_implicit_return_register_without_a_host_exit() {
    let assign_return = |value| Instruction {
        result: None,
        result_type: None,
        operation: Operation::OpenDream {
            opcode: 0x85,
            operands: vec![OpenDreamOperand::Reference {
                kind: 2,
                payload: None,
            }],
            inputs: vec![ValueId(value)],
            output_count: 0,
        },
        span: BytecodeSpan { start: 1, end: 2 },
    };
    let load_return = |id| {
        instruction(
            id,
            ValueType::Tuple(vec![ValueType::Dynamic]),
            Operation::OpenDream {
                opcode: 0x06,
                operands: vec![OpenDreamOperand::Reference {
                    kind: 2,
                    payload: None,
                }],
                inputs: vec![],
                output_count: 1,
            },
        )
    };
    let test_module = module(
        vec![],
        vec![
            instruction(
                0,
                ValueType::Dynamic,
                Operation::CreateList { values: vec![] },
            ),
            assign_return(0),
            load_return(1),
            instruction(
                2,
                ValueType::Dynamic,
                Operation::TupleElement {
                    tuple: ValueId(1),
                    index: 0,
                },
            ),
        ],
        ValueId(2),
    );
    let mut interpreted = EcsVm::new(test_module.clone()).unwrap();
    let mut native = EcsVm::new(test_module).unwrap();
    native.set_full_native_enabled(true);

    let DmValue::List(expected) = interpreted.invoke(0, vec![]).unwrap() else {
        panic!("interpreted return register changed type");
    };
    let DmValue::List(actual) = native.invoke(0, vec![]).unwrap() else {
        panic!("native return register changed type");
    };
    assert_eq!(actual.values(), expected.values());
    assert_eq!(native.native_handle_counts(), (0, 0));
    assert_eq!(native.lifetime_instruction_counts().0, 0);
}

#[test]
fn full_native_terminal_implicit_return_load_preserves_canonical_value() {
    let test_module = module(
        vec![],
        vec![
            instruction(
                0,
                ValueType::Dynamic,
                Operation::CreateList { values: vec![] },
            ),
            Instruction {
                result: None,
                result_type: None,
                operation: Operation::OpenDream {
                    opcode: 0x85,
                    operands: vec![OpenDreamOperand::Reference {
                        kind: 2,
                        payload: None,
                    }],
                    inputs: vec![ValueId(0)],
                    output_count: 0,
                },
                span: BytecodeSpan { start: 1, end: 2 },
            },
            instruction(
                1,
                ValueType::Tuple(vec![ValueType::Dynamic]),
                Operation::OpenDream {
                    opcode: 0x06,
                    operands: vec![OpenDreamOperand::Reference {
                        kind: 2,
                        payload: None,
                    }],
                    inputs: vec![],
                    output_count: 1,
                },
            ),
        ],
        ValueId(1),
    );
    let mut interpreted = EcsVm::new(test_module.clone()).unwrap();
    let mut native = EcsVm::new(test_module).unwrap();
    native.set_full_native_enabled(true);

    let DmValue::List(expected) = interpreted.invoke(0, vec![]).unwrap() else {
        panic!("interpreted terminal return register changed type");
    };
    let DmValue::List(actual) = native.invoke(0, vec![]).unwrap() else {
        panic!("native terminal return register changed type");
    };
    assert_eq!(actual.values(), expected.values());
    assert_eq!(native.native_handle_counts(), (0, 0));
    assert_eq!(native.lifetime_instruction_counts().0, 0);
}

#[test]
fn full_native_equality_preserves_list_identity() {
    use rustydream_ir::mir::BinaryOperation;
    let test_module = module(
        vec![],
        vec![
            instruction(
                0,
                ValueType::Dynamic,
                Operation::CreateList { values: vec![] },
            ),
            instruction(
                1,
                ValueType::Dynamic,
                Operation::CreateList { values: vec![] },
            ),
            instruction(
                2,
                ValueType::Number,
                Operation::Binary {
                    operation: BinaryOperation::Equal,
                    lhs: ValueId(0),
                    rhs: ValueId(0),
                },
            ),
            instruction(
                3,
                ValueType::Number,
                Operation::Binary {
                    operation: BinaryOperation::Equal,
                    lhs: ValueId(0),
                    rhs: ValueId(1),
                },
            ),
            instruction(
                4,
                ValueType::Number,
                Operation::Binary {
                    operation: BinaryOperation::Subtract,
                    lhs: ValueId(2),
                    rhs: ValueId(3),
                },
            ),
        ],
        ValueId(4),
    );
    let mut interpreted = EcsVm::new(test_module.clone()).unwrap();
    let mut native = EcsVm::new(test_module).unwrap();
    native.set_full_native_enabled(true);

    assert_eq!(native.invoke(0, vec![]), interpreted.invoke(0, vec![]));
    assert_eq!(native.invoke(0, vec![]).unwrap(), DmValue::Number(1.0));
}

#[test]
fn full_native_direct_locals_preserve_earlier_scalar_loads_across_host_boundaries() {
    let store = |index, value| Instruction {
        result: None,
        result_type: None,
        operation: Operation::Store {
            place: rustydream_ir::mir::Place::Local(index),
            value: ValueId(value),
        },
        span: BytecodeSpan { start: 0, end: 1 },
    };
    let procedure = Procedure {
        id: 0,
        name: "direct_local_history".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 9,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            exception: None,
            instructions: vec![
                instruction(
                    0,
                    ValueType::Type,
                    Operation::Constant {
                        value: ConstantValue::Type(42),
                    },
                ),
                store(8, 0),
                instruction(
                    1,
                    ValueType::Type,
                    Operation::Load {
                        place: rustydream_ir::mir::Place::Local(8),
                    },
                ),
                instruction(
                    2,
                    ValueType::Null,
                    Operation::Constant {
                        value: ConstantValue::Null,
                    },
                ),
                store(0, 2),
                instruction(
                    3,
                    ValueType::Dynamic,
                    Operation::CreateList {
                        values: vec![ValueId(2)],
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(1) },
        }],
    };
    let test_module = mir::Module {
        type_count: 43,
        procedures: vec![procedure],
        ..Default::default()
    };
    let mut interpreted = EcsVm::new(test_module.clone()).unwrap();
    let mut native = EcsVm::new(test_module).unwrap();
    native.set_full_native_enabled(true);

    assert_eq!(native.invoke(0, vec![]), interpreted.invoke(0, vec![]));
    assert_eq!(native.invoke(0, vec![]).unwrap(), DmValue::Type(42));
}

#[test]
fn full_native_bulk_reference_reads_address_exposed_local_canonically() {
    let test_module = mir::Module {
        procedures: vec![Procedure {
            id: 0,
            name: "bulk_referenced_local".into(),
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
                    instruction(
                        0,
                        ValueType::Number,
                        Operation::Constant {
                            value: ConstantValue::Number(42.0),
                        },
                    ),
                    Instruction {
                        result: None,
                        result_type: None,
                        operation: Operation::OpenDream {
                            opcode: 0x85,
                            operands: vec![OpenDreamOperand::Reference {
                                kind: 9,
                                payload: Some(0),
                            }],
                            inputs: vec![ValueId(0)],
                            output_count: 0,
                        },
                        span: BytecodeSpan { start: 1, end: 2 },
                    },
                    instruction(
                        1,
                        ValueType::Tuple(vec![ValueType::Dynamic]),
                        Operation::OpenDream {
                            opcode: 0x87,
                            operands: vec![OpenDreamOperand::Reference {
                                kind: 9,
                                payload: Some(0),
                            }],
                            inputs: vec![],
                            output_count: 1,
                        },
                    ),
                    instruction(
                        2,
                        ValueType::Dynamic,
                        Operation::TupleElement {
                            tuple: ValueId(1),
                            index: 0,
                        },
                    ),
                ],
                terminator: Terminator::Return { value: ValueId(2) },
            }],
        }],
        ..Default::default()
    };
    let mut interpreted = EcsVm::new(test_module.clone()).unwrap();
    let mut native = EcsVm::new(test_module).unwrap();
    native.set_full_native_enabled(true);

    assert_eq!(native.invoke(0, vec![]), interpreted.invoke(0, vec![]));
    assert_eq!(native.invoke(0, vec![]).unwrap(), DmValue::Number(42.0));
    assert_eq!(native.lifetime_instruction_counts().0, 0);
}

#[test]
fn full_native_batched_loop_commits_equal_valued_direct_writes() {
    use rustydream_ir::mir::{BinaryOperation, Place};

    let store_local = |value| Instruction {
        result: None,
        result_type: None,
        operation: Operation::Store {
            place: Place::Local(0),
            value: ValueId(value),
        },
        span: BytecodeSpan { start: 0, end: 1 },
    };
    let procedure = Procedure {
        id: 0,
        name: "batched_equal_write_loop".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 1,
        entry: BlockId(0),
        blocks: vec![
            BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                exception: None,
                instructions: vec![
                    instruction(
                        0,
                        ValueType::Number,
                        Operation::Constant {
                            value: ConstantValue::Number(2.0),
                        },
                    ),
                    store_local(0),
                ],
                terminator: Terminator::Jump {
                    target: BlockId(1),
                    arguments: vec![],
                },
            },
            BasicBlock {
                id: BlockId(1),
                bytecode_offset: 10,
                parameters: vec![],
                exception: None,
                instructions: vec![
                    instruction(
                        1,
                        ValueType::Number,
                        Operation::Load {
                            place: Place::Local(0),
                        },
                    ),
                    instruction(
                        2,
                        ValueType::Number,
                        Operation::Constant {
                            value: ConstantValue::Number(1.0),
                        },
                    ),
                    instruction(
                        3,
                        ValueType::Number,
                        Operation::Binary {
                            operation: BinaryOperation::Subtract,
                            lhs: ValueId(1),
                            rhs: ValueId(2),
                        },
                    ),
                    store_local(3),
                    // This writes the same tagged value on both iterations.
                    // ECS clears prior-block SSA values at the back-edge, so
                    // value comparison alone cannot detect the second write.
                    instruction(
                        4,
                        ValueType::String,
                        Operation::Constant {
                            value: ConstantValue::String(0),
                        },
                    ),
                    instruction(
                        5,
                        ValueType::Dynamic,
                        Operation::CreateList {
                            values: vec![ValueId(4)],
                        },
                    ),
                ],
                terminator: Terminator::Branch {
                    condition: ValueId(3),
                    when_true: BlockId(1),
                    true_arguments: vec![],
                    when_false: BlockId(2),
                    false_arguments: vec![],
                },
            },
            BasicBlock {
                id: BlockId(2),
                bytecode_offset: 30,
                parameters: vec![],
                exception: None,
                instructions: vec![instruction(
                    6,
                    ValueType::Number,
                    Operation::Constant {
                        value: ConstantValue::Number(42.0),
                    },
                )],
                terminator: Terminator::Return { value: ValueId(6) },
            },
        ],
    };
    let test_module = mir::Module {
        strings: vec!["stable".into()],
        procedures: vec![procedure],
        ..Default::default()
    };
    let mut interpreted = EcsVm::new(test_module.clone()).unwrap();
    let mut native = EcsVm::new(test_module).unwrap();
    native.set_full_native_enabled(true);

    assert_eq!(native.invoke(0, vec![]), interpreted.invoke(0, vec![]));
    assert_eq!(native.invoke(0, vec![]).unwrap(), DmValue::Number(42.0));
}

#[test]
fn full_native_driver_preserves_nested_call_results() {
    use rustydream_ir::mir::BinaryOperation;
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
            exception: None,
            instructions: vec![
                instruction(
                    0,
                    ValueType::Number,
                    Operation::Constant {
                        value: ConstantValue::Number(3.0),
                    },
                ),
                instruction(
                    1,
                    ValueType::Number,
                    Operation::Call {
                        target: CallTarget::Global(1),
                        arguments: CallArguments::Positional(vec![ValueId(0)]),
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(1) },
        }],
    };
    let callee = Procedure {
        id: 1,
        name: "callee".into(),
        argument_count: 1,
        parameters: vec![ParameterMetadata {
            name: "value".into(),
            default: None,
        }],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 10,
            parameters: vec![],
            exception: None,
            instructions: vec![
                instruction(
                    0,
                    ValueType::Number,
                    Operation::Load {
                        place: rustydream_ir::mir::Place::Argument(0),
                    },
                ),
                instruction(
                    1,
                    ValueType::Number,
                    Operation::Constant {
                        value: ConstantValue::Number(2.0),
                    },
                ),
                instruction(
                    2,
                    ValueType::Number,
                    Operation::Binary {
                        operation: BinaryOperation::Multiply,
                        lhs: ValueId(0),
                        rhs: ValueId(1),
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(2) },
        }],
    };
    let test_module = mir::Module {
        procedures: vec![caller, callee],
        ..Default::default()
    };
    let mut interpreted = EcsVm::new(test_module.clone()).unwrap();
    let mut native = EcsVm::new(test_module).unwrap();
    native.set_full_native_enabled(true);
    native.set_profile_interval(Some(1));
    assert_eq!(native.invoke(0, vec![]), interpreted.invoke(0, vec![]));
    assert_eq!(native.invoke(0, vec![]).unwrap(), DmValue::Number(6.0));
    assert!(
        native
            .native_host_request_profile()
            .iter()
            .all(|(operation, _)| operation != "Call"),
        "global calls must push a persistent native child frame directly"
    );
}

#[test]
fn full_native_driver_preserves_branch_targets() {
    let branch_module = |condition| mir::Module {
        procedures: vec![Procedure {
            id: 0,
            name: "branch".into(),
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
                    instructions: vec![instruction(
                        0,
                        ValueType::Number,
                        Operation::Constant {
                            value: ConstantValue::Number(condition),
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
                BasicBlock {
                    id: BlockId(1),
                    bytecode_offset: 10,
                    parameters: vec![],
                    exception: None,
                    instructions: vec![instruction(
                        1,
                        ValueType::Number,
                        Operation::Constant {
                            value: ConstantValue::Number(11.0),
                        },
                    )],
                    terminator: Terminator::Return { value: ValueId(1) },
                },
                BasicBlock {
                    id: BlockId(2),
                    bytecode_offset: 20,
                    parameters: vec![],
                    exception: None,
                    instructions: vec![instruction(
                        2,
                        ValueType::Number,
                        Operation::Constant {
                            value: ConstantValue::Number(22.0),
                        },
                    )],
                    terminator: Terminator::Return { value: ValueId(2) },
                },
            ],
        }],
        ..Default::default()
    };
    for (condition, expected) in [(0.0, 22.0), (1.0, 11.0)] {
        let mut native = EcsVm::new(branch_module(condition)).unwrap();
        native.set_full_native_enabled(true);
        assert_eq!(native.invoke(0, vec![]).unwrap(), DmValue::Number(expected));
    }
    let mut string_branch = branch_module(0.0);
    string_branch.strings = vec![String::new(), "nonempty".into()];
    let procedure = &mut string_branch.procedures[0];
    procedure.argument_count = 1;
    procedure.parameters = vec![ParameterMetadata {
        name: "condition".into(),
        default: None,
    }];
    procedure.blocks[0].instructions[0] = instruction(
        0,
        ValueType::Dynamic,
        Operation::Load {
            place: rustydream_ir::mir::Place::Argument(0),
        },
    );
    let mut native = EcsVm::new(string_branch).unwrap();
    native.set_full_native_enabled(true);
    assert_eq!(
        native
            .invoke(0, vec![DmValue::String(String::new())])
            .unwrap(),
        DmValue::Number(22.0)
    );
    assert_eq!(
        native
            .invoke(0, vec![DmValue::String("nonempty".into())])
            .unwrap(),
        DmValue::Number(11.0)
    );
}

#[test]
fn full_native_dynamic_values_do_not_accumulate_transport_handles() {
    let dynamic_module = module(
        vec!["value=".into(), format!("\u{ff00}")],
        vec![
            instruction(
                0,
                ValueType::String,
                Operation::Constant {
                    value: ConstantValue::String(0),
                },
            ),
            instruction(
                1,
                ValueType::String,
                Operation::FormatString {
                    template: 1,
                    values: vec![ValueId(0)],
                },
            ),
            instruction(
                2,
                ValueType::Dynamic,
                Operation::CreateList {
                    values: vec![ValueId(1)],
                },
            ),
        ],
        ValueId(2),
    );
    let mut vm = EcsVm::new(dynamic_module).unwrap();
    vm.set_full_native_enabled(true);
    for _ in 0..10_000 {
        let DmValue::List(value) = vm.invoke(0, vec![]).unwrap() else {
            panic!("full native dynamic result changed type");
        };
        assert_eq!(value.values(), vec![DmValue::String("value=".into())]);
    }
    assert_eq!(vm.native_handle_counts(), (0, 0));
}
