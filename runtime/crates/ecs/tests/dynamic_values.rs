use rustydream_ecs::{DmList, DmValue, EcsVm};
use rustydream_ir::mir::{
    self, BasicBlock, BlockId, BytecodeSpan, CallArguments, CallTarget, ConstantValue, Instruction,
    OpenDreamOperand, Operation, ParameterMetadata, Place, Procedure, Terminator, ValueId,
    ValueType,
};

fn ins(result: Option<u32>, operation: Operation) -> Instruction {
    Instruction {
        result: result.map(ValueId),
        result_type: result.map(|_| ValueType::Dynamic),
        operation,
        span: BytecodeSpan { start: 0, end: 1 },
    }
}

fn procedure(
    id: u32,
    arguments: u16,
    locals: u16,
    instructions: Vec<Instruction>,
    result: u32,
) -> Procedure {
    Procedure {
        id,
        name: format!("p{id}"),
        argument_count: arguments,
        parameters: (0..arguments)
            .map(|index| ParameterMetadata {
                name: format!("arg{index}"),
                default: None,
            })
            .collect(),
        local_count: locals,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions,
            terminator: Terminator::Return {
                value: ValueId(result),
            },
            exception: None,
        }],
    }
}

#[test]
fn dm_lists_preserve_identity_numeric_and_associative_behavior() {
    let list = DmList::new(vec![DmValue::Number(1.0)]);
    let alias = list.clone();
    assert_eq!(list, alias);
    list.set(DmValue::Number(2.0), DmValue::String("second".into()))
        .unwrap();
    assert_eq!(
        alias.get(&DmValue::Number(2.0)),
        DmValue::String("second".into())
    );

    let associative =
        DmList::associative(vec![(DmValue::String("key".into()), DmValue::Number(4.0))]);
    assert_eq!(
        associative.get(&DmValue::String("key".into())),
        DmValue::Number(4.0)
    );
    associative
        .set(DmValue::String("key".into()), DmValue::Number(9.0))
        .unwrap();
    assert_eq!(
        associative.get(&DmValue::String("key".into())),
        DmValue::Number(9.0)
    );
    assert_eq!(associative.find(&DmValue::String("key".into()), 1, 0), 1);
    let ordered = DmList::new(vec![
        DmValue::Number(2.0),
        DmValue::Number(1.0),
        DmValue::Number(2.0),
    ]);
    assert_eq!(ordered.find(&DmValue::Number(2.0), 2, 0), 3);
    assert_eq!(ordered.find(&DmValue::Number(2.0), 1, 3), 1);
    assert!(ordered.remove(&DmValue::Number(2.0)));
    assert_eq!(
        ordered.values(),
        vec![DmValue::Number(1.0), DmValue::Number(2.0)]
    );
    assert!(ordered.remove(&DmValue::Number(2.0)));
    assert!(!ordered.remove(&DmValue::Number(2.0)));

    let masked = DmList::associative(vec![
        (DmValue::String("keep".into()), DmValue::Number(1.0)),
        (DmValue::String("drop".into()), DmValue::Number(2.0)),
    ]);
    masked
        .mask(&DmValue::list(vec![DmValue::String("keep".into())]))
        .unwrap();
    assert_eq!(masked.values(), vec![DmValue::String("keep".into())]);
    assert_eq!(
        masked.get(&DmValue::String("keep".into())),
        DmValue::Number(1.0)
    );
    assert_eq!(masked.get(&DmValue::String("drop".into())), DmValue::Null);
}

#[test]
fn opendream_list_literal_preserves_mixed_positional_and_associative_entries() {
    let mut literal = procedure(
        0,
        0,
        0,
        vec![
            ins(
                Some(0),
                Operation::Constant {
                    value: ConstantValue::Null,
                },
            ),
            ins(
                Some(1),
                Operation::Constant {
                    value: ConstantValue::String(0),
                },
            ),
            ins(
                Some(2),
                Operation::Constant {
                    value: ConstantValue::String(1),
                },
            ),
            ins(
                Some(3),
                Operation::Constant {
                    value: ConstantValue::Number(10.0),
                },
            ),
            ins(
                Some(4),
                Operation::Constant {
                    value: ConstantValue::String(2),
                },
            ),
            ins(
                Some(5),
                Operation::Constant {
                    value: ConstantValue::Number(10.0),
                },
            ),
            ins(
                Some(6),
                Operation::OpenDream {
                    opcode: 0x1e,
                    operands: vec![OpenDreamOperand::Integer(3)],
                    inputs: (0..6).map(ValueId).collect(),
                    output_count: 1,
                },
            ),
            ins(
                Some(7),
                Operation::TupleElement {
                    tuple: ValueId(6),
                    index: 0,
                },
            ),
        ],
        7,
    );
    literal.blocks[0].instructions[6].result_type =
        Some(ValueType::Tuple(vec![ValueType::Dynamic]));
    let mut vm = EcsVm::new(mir::Module {
        strings: vec!["speaker ref".into(), "speaker".into(), "message".into()],
        procedures: vec![literal],
        ..Default::default()
    })
    .unwrap();
    let result = vm.invoke(0, vec![]).unwrap();
    let DmValue::AssociativeList(list) = result else {
        panic!("mixed literal did not produce a list");
    };
    assert_eq!(
        list.values(),
        vec![
            DmValue::String("speaker ref".into()),
            DmValue::String("speaker".into()),
            DmValue::String("message".into()),
        ]
    );
    assert_eq!(
        list.get(&DmValue::String("speaker ref".into())),
        DmValue::Null
    );
    assert_eq!(
        list.get(&DmValue::String("speaker".into())),
        DmValue::Number(10.0)
    );
}

#[test]
fn mir_index_store_mutates_every_alias() {
    let mutate = procedure(
        0,
        1,
        0,
        vec![
            ins(
                Some(0),
                Operation::Load {
                    place: Place::Argument(0),
                },
            ),
            ins(
                Some(1),
                Operation::Constant {
                    value: ConstantValue::Number(1.0),
                },
            ),
            ins(
                Some(2),
                Operation::Constant {
                    value: ConstantValue::Number(42.0),
                },
            ),
            ins(
                None,
                Operation::Store {
                    place: Place::Index {
                        collection: ValueId(0),
                        key: ValueId(1),
                    },
                    value: ValueId(2),
                },
            ),
            ins(
                Some(3),
                Operation::Load {
                    place: Place::Index {
                        collection: ValueId(0),
                        key: ValueId(1),
                    },
                },
            ),
        ],
        3,
    );
    let mut vm = EcsVm::new(mir::Module {
        procedures: vec![mutate],
        ..Default::default()
    })
    .unwrap();
    let list = DmList::new(vec![DmValue::Null]);
    assert_eq!(
        vm.invoke(0, vec![DmValue::List(list.clone())]).unwrap(),
        DmValue::Number(42.0)
    );
    assert_eq!(list.get(&DmValue::Number(1.0)), DmValue::Number(42.0));
}

#[test]
fn dynamic_procedure_values_are_callable() {
    let caller = procedure(
        0,
        0,
        0,
        vec![
            ins(
                Some(0),
                Operation::Constant {
                    value: ConstantValue::Procedure(1),
                },
            ),
            ins(
                Some(1),
                Operation::Constant {
                    value: ConstantValue::Number(17.0),
                },
            ),
            ins(
                Some(2),
                Operation::Call {
                    target: CallTarget::Dynamic(ValueId(0)),
                    arguments: CallArguments::Positional(vec![ValueId(1)]),
                },
            ),
        ],
        2,
    );
    let callee = procedure(
        1,
        1,
        0,
        vec![ins(
            Some(0),
            Operation::Load {
                place: Place::Argument(0),
            },
        )],
        0,
    );
    let mut vm = EcsVm::new(mir::Module {
        procedures: vec![caller, callee],
        ..Default::default()
    })
    .unwrap();
    assert_eq!(vm.invoke(0, vec![]).unwrap(), DmValue::Number(17.0));
}

#[test]
fn peek_reference_reads_arguments_globals_procs_and_list_indexes() {
    let peek = procedure(
        0,
        1,
        0,
        vec![
            ins(
                Some(0),
                Operation::PeekReference {
                    reference: OpenDreamOperand::Reference {
                        kind: 8,
                        payload: Some(0),
                    },
                    inputs: vec![],
                },
            ),
            ins(
                Some(1),
                Operation::Constant {
                    value: ConstantValue::Number(1.0),
                },
            ),
            ins(
                Some(2),
                Operation::PeekReference {
                    reference: OpenDreamOperand::Reference {
                        kind: 7,
                        payload: None,
                    },
                    inputs: vec![ValueId(0), ValueId(1)],
                },
            ),
        ],
        2,
    );
    let mut vm = EcsVm::new(mir::Module {
        procedures: vec![peek],
        ..Default::default()
    })
    .unwrap();
    let list = DmValue::list(vec![DmValue::String("found".into())]);
    assert_eq!(
        vm.invoke(0, vec![list]).unwrap(),
        DmValue::String("found".into())
    );
}

fn args_ref(result: u32) -> Instruction {
    ins(
        Some(result),
        Operation::PeekReference {
            reference: OpenDreamOperand::Reference {
                kind: 4,
                payload: None,
            },
            inputs: vec![],
        },
    )
}

#[test]
fn args_is_a_live_frame_local_list_in_both_directions() {
    let args_to_formal = procedure(
        0,
        1,
        0,
        vec![
            args_ref(0),
            ins(
                Some(1),
                Operation::Constant {
                    value: ConstantValue::Number(1.0),
                },
            ),
            ins(
                Some(2),
                Operation::Constant {
                    value: ConstantValue::Number(23.0),
                },
            ),
            ins(
                None,
                Operation::Store {
                    place: Place::Index {
                        collection: ValueId(0),
                        key: ValueId(1),
                    },
                    value: ValueId(2),
                },
            ),
            ins(
                Some(3),
                Operation::Load {
                    place: Place::Argument(0),
                },
            ),
        ],
        3,
    );
    let formal_to_args = procedure(
        1,
        1,
        0,
        vec![
            args_ref(0),
            ins(
                Some(1),
                Operation::Constant {
                    value: ConstantValue::Number(41.0),
                },
            ),
            ins(
                None,
                Operation::Store {
                    place: Place::Argument(0),
                    value: ValueId(1),
                },
            ),
            ins(
                Some(2),
                Operation::Constant {
                    value: ConstantValue::Number(1.0),
                },
            ),
            ins(
                Some(3),
                Operation::Load {
                    place: Place::Index {
                        collection: ValueId(0),
                        key: ValueId(2),
                    },
                },
            ),
        ],
        3,
    );
    let mut vm = EcsVm::new(mir::Module {
        procedures: vec![args_to_formal, formal_to_args],
        ..Default::default()
    })
    .unwrap();
    assert_eq!(
        vm.invoke(0, vec![DmValue::Number(7.0)]).unwrap(),
        DmValue::Number(23.0)
    );
    assert_eq!(
        vm.invoke(1, vec![DmValue::Number(7.0)]).unwrap(),
        DmValue::Number(41.0)
    );
}

#[test]
fn args_identity_is_stable_within_a_frame_and_distinct_across_calls() {
    let child = procedure(1, 0, 0, vec![args_ref(0)], 0);
    let caller = procedure(
        0,
        0,
        0,
        vec![
            ins(
                Some(0),
                Operation::Call {
                    target: CallTarget::Global(1),
                    arguments: CallArguments::None,
                },
            ),
            ins(
                Some(1),
                Operation::Call {
                    target: CallTarget::Global(1),
                    arguments: CallArguments::None,
                },
            ),
            ins(
                Some(2),
                Operation::CreateList {
                    values: vec![ValueId(0), ValueId(1)],
                },
            ),
        ],
        2,
    );
    let mut vm = EcsVm::new(mir::Module {
        procedures: vec![caller, child],
        ..Default::default()
    })
    .unwrap();
    let DmValue::List(result) = vm.invoke(0, vec![]).unwrap() else {
        panic!("expected list")
    };
    let DmValue::List(first) = result.get(&DmValue::Number(1.0)) else {
        panic!("expected args")
    };
    let DmValue::List(second) = result.get(&DmValue::Number(2.0)) else {
        panic!("expected args")
    };
    assert_ne!(first, second);
}

#[test]
fn call_arguments_materialize_keyed_arglist_and_forwarded_forms() {
    let mut keyed = procedure(
        0,
        0,
        0,
        vec![
            ins(
                Some(0),
                Operation::Constant {
                    value: ConstantValue::Null,
                },
            ),
            ins(
                Some(1),
                Operation::Constant {
                    value: ConstantValue::Number(11.0),
                },
            ),
            ins(
                Some(2),
                Operation::Constant {
                    value: ConstantValue::String(0),
                },
            ),
            ins(
                Some(3),
                Operation::Constant {
                    value: ConstantValue::Number(22.0),
                },
            ),
            ins(
                Some(4),
                Operation::Call {
                    target: CallTarget::Global(3),
                    arguments: CallArguments::Keyed(vec![
                        (ValueId(0), ValueId(1)),
                        (ValueId(2), ValueId(3)),
                    ]),
                },
            ),
        ],
        4,
    );
    keyed.parameters.clear();
    let arglist = procedure(
        1,
        1,
        0,
        vec![
            ins(
                Some(0),
                Operation::Load {
                    place: Place::Argument(0),
                },
            ),
            ins(
                Some(1),
                Operation::Call {
                    target: CallTarget::Global(3),
                    arguments: CallArguments::ArgList(ValueId(0)),
                },
            ),
        ],
        1,
    );
    let forwarded = procedure(
        2,
        2,
        0,
        vec![ins(
            Some(0),
            Operation::Call {
                target: CallTarget::Global(3),
                arguments: CallArguments::ForwardCurrent,
            },
        )],
        0,
    );
    let mut callee = procedure(
        3,
        2,
        0,
        vec![ins(
            Some(0),
            Operation::Load {
                place: Place::Argument(1),
            },
        )],
        0,
    );
    callee.parameters = vec![
        ParameterMetadata {
            name: "first".into(),
            default: None,
        },
        ParameterMetadata {
            name: "second".into(),
            default: None,
        },
    ];
    let mut vm = EcsVm::new(mir::Module {
        strings: vec!["second".into()],
        procedures: vec![keyed, arglist, forwarded, callee],
        ..Default::default()
    })
    .unwrap();
    assert_eq!(vm.invoke(0, vec![]).unwrap(), DmValue::Number(22.0));
    assert_eq!(
        vm.invoke(
            1,
            vec![DmValue::list(vec![
                DmValue::Number(1.0),
                DmValue::Number(33.0)
            ])]
        )
        .unwrap(),
        DmValue::Number(33.0)
    );
    assert_eq!(
        vm.invoke(2, vec![DmValue::Number(1.0), DmValue::Number(44.0)])
            .unwrap(),
        DmValue::Number(44.0)
    );
}

#[test]
fn filter_builtin_accepts_variadic_named_arglist_options() {
    let caller = procedure(
        0,
        1,
        0,
        vec![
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
                    arguments: CallArguments::ArgList(ValueId(0)),
                },
            ),
        ],
        1,
    );
    let filter = Procedure {
        id: 1,
        name: "filter".into(),
        argument_count: 1,
        parameters: vec![ParameterMetadata {
            name: "type".into(),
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
    let mut vm = EcsVm::new(mir::Module {
        procedures: vec![caller, filter],
        ..Default::default()
    })
    .unwrap();
    let options = DmValue::associative_list(vec![
        (
            DmValue::String("type".into()),
            DmValue::String("alpha".into()),
        ),
        (
            DmValue::String("render_source".into()),
            DmValue::String("lighting".into()),
        ),
        (DmValue::String("flags".into()), DmValue::Number(1.0)),
    ]);
    assert_eq!(vm.invoke(0, vec![options]).unwrap(), DmValue::Null);
}

#[test]
fn append_no_push_assigns_rhs_identity_when_target_is_null() {
    let append = procedure(
        0,
        1,
        0,
        vec![
            ins(
                Some(0),
                Operation::Load {
                    place: Place::Argument(0),
                },
            ),
            ins(
                None,
                Operation::OpenDream {
                    opcode: 0x84,
                    operands: vec![OpenDreamOperand::Reference {
                        kind: 10,
                        payload: Some(0),
                    }],
                    inputs: vec![ValueId(0)],
                    output_count: 0,
                },
            ),
            ins(
                Some(1),
                Operation::Load {
                    place: Place::Global(0),
                },
            ),
        ],
        1,
    );
    let mut vm = EcsVm::new(mir::Module {
        global_count: 1,
        procedures: vec![append],
        ..Default::default()
    })
    .unwrap();
    let rhs = DmList::new(vec![DmValue::String("entry".into())]);
    let result = vm.invoke(0, vec![DmValue::List(rhs.clone())]).unwrap();
    assert_eq!(result, DmValue::List(rhs));
}

#[test]
fn append_no_push_updates_list_len_field_without_entity_coercion() {
    let append = procedure(
        0,
        2,
        0,
        vec![
            ins(
                Some(0),
                Operation::Load {
                    place: Place::Argument(0),
                },
            ),
            ins(
                Some(1),
                Operation::Load {
                    place: Place::Argument(1),
                },
            ),
            ins(
                None,
                Operation::OpenDream {
                    opcode: 0x84,
                    operands: vec![OpenDreamOperand::Reference {
                        kind: 12,
                        payload: Some(0),
                    }],
                    inputs: vec![ValueId(0), ValueId(1)],
                    output_count: 0,
                },
            ),
            ins(
                Some(2),
                Operation::Load {
                    place: Place::Argument(0),
                },
            ),
        ],
        2,
    );
    let mut vm = EcsVm::new(mir::Module {
        strings: vec!["len".into()],
        procedures: vec![append],
        ..Default::default()
    })
    .unwrap();
    let list = DmList::new(vec![DmValue::Number(1.0), DmValue::Number(2.0)]);
    let result = vm
        .invoke(0, vec![DmValue::List(list.clone()), DmValue::Number(3.0)])
        .unwrap();
    assert_eq!(result, DmValue::List(list.clone()));
    assert_eq!(list.len(), 5);
}

#[test]
fn open_dream_arctan2_uses_permissive_null_numeric_payloads() {
    let atan2 = procedure(
        0,
        2,
        0,
        vec![
            ins(
                Some(0),
                Operation::Load {
                    place: Place::Argument(0),
                },
            ),
            ins(
                Some(1),
                Operation::Load {
                    place: Place::Argument(1),
                },
            ),
            ins(
                Some(2),
                Operation::OpenDream {
                    opcode: 0x7f,
                    operands: vec![],
                    inputs: vec![ValueId(0), ValueId(1)],
                    output_count: 1,
                },
            ),
        ],
        2,
    );
    let mut vm = EcsVm::new(mir::Module {
        procedures: vec![atan2],
        ..Default::default()
    })
    .unwrap();
    assert_eq!(
        vm.invoke(0, vec![DmValue::Null, DmValue::Null]).unwrap(),
        DmValue::Number(0.0)
    );
    assert_eq!(
        vm.invoke(0, vec![DmValue::Number(1.0), DmValue::Null])
            .unwrap(),
        DmValue::Number(90.0)
    );
}

#[test]
fn append_no_push_splices_rhs_list_elements_instead_of_nesting_the_list() {
    let append = procedure(
        0,
        1,
        0,
        vec![
            ins(
                Some(0),
                Operation::Constant {
                    value: ConstantValue::String(0),
                },
            ),
            ins(
                Some(1),
                Operation::CreateList {
                    values: vec![ValueId(0)],
                },
            ),
            ins(
                None,
                Operation::Store {
                    place: Place::Global(0),
                    value: ValueId(1),
                },
            ),
            ins(
                Some(2),
                Operation::Load {
                    place: Place::Argument(0),
                },
            ),
            ins(
                None,
                Operation::OpenDream {
                    opcode: 0x84,
                    operands: vec![OpenDreamOperand::Reference {
                        kind: 10,
                        payload: Some(0),
                    }],
                    inputs: vec![ValueId(2)],
                    output_count: 0,
                },
            ),
            ins(
                Some(3),
                Operation::Load {
                    place: Place::Global(0),
                },
            ),
        ],
        3,
    );
    let mut vm = EcsVm::new(mir::Module {
        strings: vec!["first".into()],
        global_count: 1,
        procedures: vec![append],
        ..Default::default()
    })
    .unwrap();
    let result = vm
        .invoke(
            0,
            vec![DmValue::list(vec![
                DmValue::String("second".into()),
                DmValue::String("third".into()),
            ])],
        )
        .unwrap();

    let DmValue::List(result) = result else {
        panic!("expected list result")
    };
    assert_eq!(
        result.values(),
        vec![
            DmValue::String("first".into()),
            DmValue::String("second".into()),
            DmValue::String("third".into()),
        ]
    );
}

#[test]
fn multiply_reference_updates_the_referenced_local_and_pushes_the_result() {
    let multiply = procedure(
        0,
        0,
        1,
        vec![
            ins(
                Some(0),
                Operation::Constant {
                    value: ConstantValue::Number(3.0),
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
                Some(1),
                Operation::Constant {
                    value: ConstantValue::Number(4.0),
                },
            ),
            ins(
                Some(2),
                Operation::OpenDream {
                    opcode: 0x0b,
                    operands: vec![OpenDreamOperand::Reference {
                        kind: 9,
                        payload: Some(0),
                    }],
                    inputs: vec![ValueId(1)],
                    output_count: 1,
                },
            ),
        ],
        2,
    );
    let mut vm = EcsVm::new(mir::Module {
        procedures: vec![multiply],
        ..Default::default()
    })
    .unwrap();
    assert_eq!(vm.invoke(0, vec![]).unwrap(), DmValue::Number(12.0));
}

#[test]
fn bit_or_of_lists_returns_a_distinct_ordered_union() {
    let union = procedure(
        0,
        2,
        0,
        vec![
            ins(
                Some(0),
                Operation::Load {
                    place: Place::Argument(0),
                },
            ),
            ins(
                Some(1),
                Operation::Load {
                    place: Place::Argument(1),
                },
            ),
            ins(
                Some(2),
                Operation::OpenDream {
                    opcode: 0x2b,
                    operands: vec![],
                    inputs: vec![ValueId(0), ValueId(1)],
                    output_count: 1,
                },
            ),
        ],
        2,
    );
    let lhs = DmList::new(vec![DmValue::Number(1.0), DmValue::Number(2.0)]);
    let rhs = DmList::new(vec![DmValue::Number(2.0), DmValue::Number(3.0)]);
    let mut vm = EcsVm::new(mir::Module {
        procedures: vec![union],
        ..Default::default()
    })
    .unwrap();
    let DmValue::List(result) = vm
        .invoke(0, vec![DmValue::List(lhs.clone()), DmValue::List(rhs)])
        .unwrap()
    else {
        panic!("expected list union")
    };
    assert_eq!(
        result.values(),
        vec![
            DmValue::Number(1.0),
            DmValue::Number(2.0),
            DmValue::Number(3.0)
        ]
    );
    assert_eq!(
        lhs.values(),
        vec![DmValue::Number(1.0), DmValue::Number(2.0)]
    );
}

#[test]
fn assigning_list_len_through_a_dereference_resizes_the_list() {
    let clear = procedure(
        0,
        1,
        0,
        vec![
            ins(
                Some(0),
                Operation::Load {
                    place: Place::Argument(0),
                },
            ),
            ins(
                None,
                Operation::OpenDream {
                    opcode: 0x9a,
                    operands: vec![
                        OpenDreamOperand::Float(0.0),
                        OpenDreamOperand::Reference {
                            kind: 12,
                            payload: Some(0),
                        },
                    ],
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
        ],
        1,
    );
    let list = DmList::new(vec![DmValue::Number(1.0), DmValue::Number(2.0)]);
    let mut vm = EcsVm::new(mir::Module {
        strings: vec!["len".into()],
        procedures: vec![clear],
        ..Default::default()
    })
    .unwrap();
    vm.invoke(0, vec![DmValue::List(list.clone())]).unwrap();
    assert!(list.is_empty());
}
