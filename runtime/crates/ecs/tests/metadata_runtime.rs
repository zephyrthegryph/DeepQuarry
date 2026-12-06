use std::collections::BTreeMap;
use std::time::Duration;

use rustydream_ecs::{DmOutputTarget, DmValue, EcsVm, GeneratedRuntime, MetadataRuntime};
use rustydream_ir::mir::{
    BasicBlock, BlockId, BytecodeSpan, CallArguments, CallTarget, ConstantValue, Instruction,
    OpenDreamOperand, Operation, ParameterMetadata, Procedure, Terminator, ValueId, ValueType,
};
use rustydream_ir::{Constant, Global, Program, TypeDefinition, mir};
use rustydream_native_core::{ResolvedTypeQuery, TypeQuery};

fn fixture() -> Program {
    Program {
        types: vec![
            TypeDefinition {
                id: Some(0),
                path: "/datum".into(),
                variables: BTreeMap::from([
                    ("name".into(), Constant::String("datum".into())),
                    ("shared".into(), Constant::Number(1.0)),
                ]),
                procedures: BTreeMap::from([("Run".into(), vec![10])]),
                global_variables: BTreeMap::from([("static_cache".into(), 7)]),
                verbs: vec!["Run".into()],
                ..Default::default()
            },
            TypeDefinition {
                id: Some(1),
                path: "/datum/child".into(),
                parent_id: Some(0),
                variables: BTreeMap::from([
                    ("shared".into(), Constant::Number(2.0)),
                    ("child".into(), Constant::Number(3.0)),
                ]),
                procedures: BTreeMap::from([("Run".into(), vec![11, 12])]),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

#[test]
fn forced_host_preemption_preserves_tick_usage_until_dm_work_yields() {
    let program = Program {
        types: vec![TypeDefinition {
            id: Some(0),
            path: "/world".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let runtime = MetadataRuntime::from_program(&program).unwrap();
    let procedure = Procedure {
        id: 0,
        name: "bounded_work".into(),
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
                result_type: Some(ValueType::Dynamic),
                operation: Operation::Constant {
                    value: ConstantValue::Number(42.0),
                },
                span: BytecodeSpan { start: 0, end: 1 },
            }],
            terminator: Terminator::Return { value: ValueId(0) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::with_runtime(
        mir::Module {
            type_count: 1,
            procedures: vec![procedure],
            ..Default::default()
        },
        runtime,
    )
    .unwrap();
    let world = vm.allocate(0).unwrap();
    let fiber = vm.spawn(0).unwrap();
    vm.set_scheduler_tick_duration(Duration::from_secs(1));
    vm.set_scheduler_wall_slice(Duration::ZERO);

    let tick_before_preemption = vm.scheduler_tick();
    let time_before_preemption = vm.world_time();
    vm.run_scheduler_slice();

    assert!(matches!(
        vm.load_field(world, "tick_usage").unwrap(),
        DmValue::Number(usage) if usage > 0.0
    ));
    assert_eq!(
        vm.fiber_state(fiber),
        Some(&rustydream_ecs::FiberState::Ready)
    );
    assert_eq!(vm.scheduler_tick(), tick_before_preemption);
    assert_eq!(vm.world_time(), time_before_preemption);

    vm.set_scheduler_wall_slice(Duration::from_secs(1));
    vm.run_scheduler_slice();

    assert_eq!(
        vm.load_field(world, "tick_usage").unwrap(),
        DmValue::Number(0.0)
    );
}

#[test]
fn metadata_runtime_preserves_inheritance_defaults_fields_and_dispatch() {
    let program = fixture();
    let runtime = MetadataRuntime::from_program(&program).unwrap();
    assert!(runtime.is_subtype(1, 0));
    assert_eq!(runtime.type_global_id(1, "static_cache"), Some(7));
    assert_eq!(runtime.resolve_proc(1, "Run", 0), Some(12));
    assert_eq!(runtime.resolve_proc(1, "Run", 1), Some(11));
    assert_eq!(runtime.resolve_proc(1, "Run", 2), Some(10));
    assert_eq!(runtime.resolve_parent_proc(1, 12, "Run"), Some(11));
    assert_eq!(runtime.resolve_parent_proc(1, 11, "Run"), Some(10));
    assert_eq!(
        runtime.initial_field(1, "shared"),
        Some(DmValue::Number(2.0))
    );

    let module = mir::Module {
        type_count: 2,
        global_count: 8,
        ..Default::default()
    };
    let mut vm = EcsVm::with_runtime(module, runtime).unwrap();
    let entity = vm.allocate(1).unwrap();
    vm.store_global(7, DmValue::String("cached".into()))
        .unwrap();
    assert_eq!(
        vm.load_field(entity, "static_cache").unwrap(),
        DmValue::String("cached".into())
    );
    vm.store_field(entity, "static_cache", DmValue::Number(9.0))
        .unwrap();
    assert_eq!(vm.load_global(7).unwrap(), DmValue::Number(9.0));
    assert_eq!(vm.load_field(entity, "type").unwrap(), DmValue::Type(1));
    assert_eq!(
        vm.load_field(entity, "parent_type").unwrap(),
        DmValue::Type(0)
    );
    assert_eq!(
        vm.load_field(entity, "name").unwrap(),
        DmValue::String("datum".into())
    );
    assert_eq!(
        vm.load_field(entity, "shared").unwrap(),
        DmValue::Number(2.0)
    );
    let DmValue::List(verbs) = vm.load_field(entity, "verbs").unwrap() else {
        panic!("verbs was not a DM list")
    };
    assert_eq!(verbs.values(), vec![DmValue::Procedure(12)]);
    verbs.cut(1, 0);
    assert!(
        matches!(vm.load_field(entity, "verbs").unwrap(), DmValue::List(list) if list.is_empty())
    );
    vm.store_field(entity, "name", DmValue::String("changed".into()))
        .unwrap();
    vm.change_type(entity, 0).unwrap();
    assert_eq!(vm.load_field(entity, "type").unwrap(), DmValue::Type(0));
    assert_eq!(vm.load_field(entity, "parent_type").unwrap(), DmValue::Null);
    assert!(
        vm.store_field(entity, "parent_type", DmValue::Type(1))
            .is_err()
    );
    assert_eq!(
        vm.load_field(entity, "name").unwrap(),
        DmValue::String("changed".into())
    );
    assert!(vm.load_field(entity, "child").is_err());
}

#[test]
fn world_params_is_an_associative_list_and_can_be_configured_before_allocation() {
    let program = Program {
        types: vec![TypeDefinition {
            id: Some(0),
            path: "/world".into(),
            variables: BTreeMap::from([("params".into(), Constant::Null)]),
            ..Default::default()
        }],
        ..Default::default()
    };
    let runtime = MetadataRuntime::from_program(&program).unwrap();
    let module = mir::Module {
        type_count: 1,
        ..Default::default()
    };
    let mut vm = EcsVm::with_runtime(module, runtime).unwrap();
    vm.set_world_params([("config-directory".into(), "config/test".into())])
        .unwrap();
    let world = vm.allocate(0).unwrap();
    let params = vm.load_field(world, "params").unwrap();

    assert_eq!(
        vm.load_index(&params, &DmValue::String("config-directory".into()))
            .unwrap(),
        DmValue::String("config/test".into())
    );
}

#[test]
fn client_mob_association_is_visible_from_both_dm_objects() {
    let program = Program {
        types: vec![
            TypeDefinition {
                id: Some(0),
                path: "/client".into(),
                variables: BTreeMap::from([("mob".into(), Constant::Null)]),
                ..Default::default()
            },
            TypeDefinition {
                id: Some(1),
                path: "/mob".into(),
                variables: BTreeMap::from([("client".into(), Constant::Null)]),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let runtime = MetadataRuntime::from_program(&program).unwrap();
    let mut vm = EcsVm::with_runtime(
        mir::Module {
            type_count: 2,
            global_count: 8,
            ..Default::default()
        },
        runtime,
    )
    .unwrap();
    let client = vm.allocate(0).unwrap();
    let mob = vm.allocate(1).unwrap();
    let replacement_mob = vm.allocate(1).unwrap();
    vm.associate_client_mob(client, mob).unwrap();
    assert_eq!(vm.load_field(client, "mob").unwrap(), DmValue::Entity(mob));
    assert_eq!(
        vm.load_field(mob, "client").unwrap(),
        DmValue::Entity(client)
    );
    vm.store_field(client, "mob", DmValue::Entity(replacement_mob))
        .unwrap();
    assert_eq!(
        vm.load_field(client, "mob").unwrap(),
        DmValue::Entity(replacement_mob)
    );
    assert_eq!(vm.load_field(mob, "client").unwrap(), DmValue::Null);
    assert_eq!(
        vm.load_field(replacement_mob, "client").unwrap(),
        DmValue::Entity(client)
    );
    vm.store_field(client, "mob", DmValue::Null).unwrap();
    assert_eq!(vm.load_field(client, "mob").unwrap(), DmValue::Null);
    assert_eq!(
        vm.load_field(replacement_mob, "client").unwrap(),
        DmValue::Null
    );
    vm.associate_client_mob(client, mob).unwrap();
    vm.delete(client).unwrap();
    assert_eq!(vm.load_field(mob, "client").unwrap(), DmValue::Null);
}

#[test]
fn dynamically_allocated_atoms_have_live_spatial_builtins() {
    let program = Program {
        types: vec![
            TypeDefinition {
                id: Some(0),
                path: "/atom".into(),
                variables: BTreeMap::from([
                    ("loc".into(), Constant::Null),
                    ("contents".into(), Constant::Null),
                ]),
                ..Default::default()
            },
            TypeDefinition {
                id: Some(1),
                path: "/atom/movable".into(),
                parent: Some("/atom".into()),
                parent_id: Some(0),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let runtime = MetadataRuntime::from_program(&program).unwrap();
    let mut vm = EcsVm::with_runtime(
        mir::Module {
            type_count: 2,
            ..Default::default()
        },
        runtime,
    )
    .unwrap();
    let container = vm.allocate(0).unwrap();
    let child = vm.allocate(1).unwrap();
    let DmValue::List(contents) = vm.load_field(container, "contents").unwrap() else {
        panic!("atom.contents was not a list")
    };
    assert!(contents.values().is_empty());
    vm.store_field(child, "loc", DmValue::Entity(container))
        .unwrap();
    let DmValue::List(contents) = vm.load_field(container, "contents").unwrap() else {
        panic!("atom.contents was not a list")
    };
    assert_eq!(contents.values(), vec![DmValue::Entity(child)]);
    assert_eq!(
        vm.load_field(child, "loc").unwrap(),
        DmValue::Entity(container)
    );
    let DmValue::List(vis_contents) = vm.load_field(container, "vis_contents").unwrap() else {
        panic!("atom.vis_contents was not a list")
    };
    vis_contents.push(DmValue::Entity(child)).unwrap();
    let DmValue::List(same_vis_contents) = vm.load_field(container, "vis_contents").unwrap() else {
        panic!("atom.vis_contents was not a list")
    };
    assert_eq!(same_vis_contents.values(), vec![DmValue::Entity(child)]);
}

#[test]
fn client_screen_and_images_are_persistent_host_backed_lists() {
    let program = Program {
        types: vec![TypeDefinition {
            id: Some(0),
            path: "/client".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let runtime = MetadataRuntime::from_program(&program).unwrap();
    let mut vm = EcsVm::with_runtime(
        mir::Module {
            type_count: 1,
            ..Default::default()
        },
        runtime,
    )
    .unwrap();
    let client = vm.allocate(0).unwrap();
    let marker = vm.allocate(0).unwrap();

    let DmValue::List(screen) = vm.load_field(client, "screen").unwrap() else {
        panic!("client.screen was not a list")
    };
    screen.push(DmValue::Entity(marker)).unwrap();
    assert!(matches!(
        vm.load_field(client, "screen").unwrap(),
        DmValue::List(list) if list.contains(&DmValue::Entity(marker))
    ));
    assert!(matches!(
        vm.load_field(client, "images").unwrap(),
        DmValue::List(list) if list.is_empty()
    ));
}

#[test]
fn proc_path_typesof_metadata_exposes_managed_global_initializers() {
    let program = Program {
        types: vec![TypeDefinition {
            id: Some(7),
            path: "/datum/controller/global_vars".into(),
            ..Default::default()
        }],
        procedures: vec![
            rustydream_ir::Procedure {
                id: 10,
                name: "InitGlobalareas_by_type".into(),
                owning_type_id: Some(7),
                ..Default::default()
            },
            rustydream_ir::Procedure {
                id: 11,
                name: "InitGlobalfoo".into(),
                owning_type_id: Some(7),
                ..Default::default()
            },
            rustydream_ir::Procedure {
                id: 12,
                name: "Initialize".into(),
                owning_type_id: Some(7),
                // OpenDream attribute bit for shorthand `/type/Foo()` rather
                // than an explicit `/type/proc/Foo()` declaration.
                attributes: 0x2,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let runtime = MetadataRuntime::from_program(&program).unwrap();
    assert_eq!(
        runtime.resolve_type_query(&TypeQuery::Path(
            "/datum/controller/global_vars/proc".into()
        )),
        ResolvedTypeQuery::Procs(vec![10, 11])
    );
}

#[test]
fn world_log_is_a_semantic_output_target_and_null_output_is_a_noop() {
    let program = Program {
        types: vec![TypeDefinition {
            id: Some(0),
            path: "/world".into(),
            variables: BTreeMap::from([("log".into(), Constant::Null)]),
            ..Default::default()
        }],
        ..Default::default()
    };
    let runtime = MetadataRuntime::from_program(&program).unwrap();
    let observer = runtime.clone();
    let procedure = Procedure {
        id: 0,
        name: "output".into(),
        argument_count: 1,
        parameters: vec![ParameterMetadata {
            name: "world".into(),
            default: None,
        }],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![
                Instruction {
                    result: Some(ValueId(0)),
                    result_type: Some(ValueType::Dynamic),
                    operation: Operation::Load {
                        place: rustydream_ir::mir::Place::Argument(0),
                    },
                    span: BytecodeSpan { start: 0, end: 1 },
                },
                Instruction {
                    result: Some(ValueId(1)),
                    result_type: Some(ValueType::String),
                    operation: Operation::Constant {
                        value: ConstantValue::String(0),
                    },
                    span: BytecodeSpan { start: 0, end: 1 },
                },
                Instruction {
                    result: None,
                    result_type: None,
                    operation: Operation::OpenDream {
                        opcode: 0x4e,
                        operands: vec![OpenDreamOperand::Reference {
                            kind: 12,
                            payload: Some(1),
                        }],
                        inputs: vec![ValueId(0), ValueId(1)],
                        output_count: 0,
                    },
                    span: BytecodeSpan { start: 0, end: 1 },
                },
                Instruction {
                    result: Some(ValueId(2)),
                    result_type: Some(ValueType::Null),
                    operation: Operation::Constant {
                        value: ConstantValue::Null,
                    },
                    span: BytecodeSpan { start: 0, end: 1 },
                },
                Instruction {
                    result: None,
                    result_type: None,
                    operation: Operation::OpenDream {
                        opcode: 0x4d,
                        operands: vec![],
                        inputs: vec![ValueId(2), ValueId(1)],
                        output_count: 0,
                    },
                    span: BytecodeSpan { start: 0, end: 1 },
                },
            ],
            terminator: Terminator::Return { value: ValueId(2) },
            exception: None,
        }],
    };
    let module = mir::Module {
        strings: vec!["hello".into(), "log".into()],
        procedures: vec![procedure],
        type_count: 1,
        ..Default::default()
    };
    let mut vm = EcsVm::with_runtime(module, runtime).unwrap();
    let world = vm.allocate(0).unwrap();
    vm.invoke(0, vec![DmValue::Entity(world)]).unwrap();
    let events = observer.output_events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].target, DmOutputTarget::WorldLog);
    assert_eq!(events[0].value, DmValue::String("hello".into()));
}

#[test]
fn global_initializer_can_read_and_write_preallocated_world_fields() {
    let program = Program {
        types: vec![TypeDefinition {
            id: Some(0),
            path: "/world".into(),
            variables: BTreeMap::from([(
                "status".into(),
                Constant::String("uninitialized".into()),
            )]),
            init_procedure: Some(1),
            ..Default::default()
        }],
        ..Default::default()
    };
    let tuple_one = ValueType::Tuple(vec![ValueType::Dynamic]);
    let module = mir::Module {
        strings: vec!["started-by-global-init".into(), "status".into()],
        procedures: vec![Procedure {
            id: 0,
            name: "<global_init>".into(),
            argument_count: 0,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                instructions: vec![
                    Instruction {
                        result: Some(ValueId(0)),
                        result_type: Some(ValueType::String),
                        operation: Operation::Constant {
                            value: ConstantValue::String(0),
                        },
                        span: BytecodeSpan { start: 0, end: 1 },
                    },
                    Instruction {
                        result: Some(ValueId(1)),
                        result_type: Some(tuple_one.clone()),
                        operation: Operation::OpenDream {
                            opcode: 0x06,
                            operands: vec![OpenDreamOperand::Reference {
                                kind: 5,
                                payload: None,
                            }],
                            inputs: vec![],
                            output_count: 1,
                        },
                        span: BytecodeSpan { start: 1, end: 2 },
                    },
                    Instruction {
                        result: Some(ValueId(2)),
                        result_type: Some(ValueType::Dynamic),
                        operation: Operation::TupleElement {
                            tuple: ValueId(1),
                            index: 0,
                        },
                        span: BytecodeSpan { start: 2, end: 3 },
                    },
                    Instruction {
                        result: None,
                        result_type: None,
                        operation: Operation::OpenDream {
                            opcode: 0x85,
                            operands: vec![OpenDreamOperand::Reference {
                                kind: 12,
                                payload: Some(1),
                            }],
                            inputs: vec![ValueId(2), ValueId(0)],
                            output_count: 0,
                        },
                        span: BytecodeSpan { start: 3, end: 4 },
                    },
                    Instruction {
                        result: Some(ValueId(3)),
                        result_type: Some(tuple_one),
                        operation: Operation::OpenDream {
                            opcode: 0x86,
                            operands: vec![
                                OpenDreamOperand::Reference {
                                    kind: 5,
                                    payload: None,
                                },
                                OpenDreamOperand::String(1),
                            ],
                            inputs: vec![],
                            output_count: 1,
                        },
                        span: BytecodeSpan { start: 4, end: 5 },
                    },
                    Instruction {
                        result: Some(ValueId(4)),
                        result_type: Some(ValueType::Dynamic),
                        operation: Operation::TupleElement {
                            tuple: ValueId(3),
                            index: 0,
                        },
                        span: BytecodeSpan { start: 5, end: 6 },
                    },
                ],
                terminator: Terminator::Return { value: ValueId(4) },
                exception: None,
            }],
        }],
        type_count: 1,
        ..Default::default()
    };
    let runtime = MetadataRuntime::from_program(&program).unwrap();
    let mut vm = EcsVm::with_runtime(module, runtime).unwrap();
    let world = vm.allocate(0).unwrap();

    assert_eq!(
        vm.load_field(world, "status").unwrap(),
        DmValue::String("uninitialized".into())
    );
    assert_eq!(
        vm.invoke(0, vec![]).unwrap(),
        DmValue::String("started-by-global-init".into())
    );
    assert_eq!(
        vm.load_field(world, "status").unwrap(),
        DmValue::String("started-by-global-init".into())
    );
}

#[test]
fn global_vars_is_a_stable_live_write_through_associative_proxy() {
    let program = Program {
        globals: vec![Global {
            id: Some(0),
            name: "score".into(),
            value: Constant::Number(1.0),
        }],
        ..Default::default()
    };
    let proxy_proc = Procedure {
        id: 0,
        name: "globals".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![
                Instruction {
                    result: Some(ValueId(0)),
                    result_type: Some(ValueType::Tuple(vec![ValueType::Dynamic])),
                    operation: Operation::OpenDream {
                        opcode: 0x5f,
                        operands: vec![],
                        inputs: vec![],
                        output_count: 1,
                    },
                    span: BytecodeSpan { start: 0, end: 1 },
                },
                Instruction {
                    result: Some(ValueId(1)),
                    result_type: Some(ValueType::Dynamic),
                    operation: Operation::TupleElement {
                        tuple: ValueId(0),
                        index: 0,
                    },
                    span: BytecodeSpan { start: 1, end: 2 },
                },
            ],
            terminator: Terminator::Return { value: ValueId(1) },
            exception: None,
        }],
    };
    let read_proc = Procedure {
        id: 1,
        name: "read".into(),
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
                result_type: Some(ValueType::Dynamic),
                operation: Operation::Load {
                    place: mir::Place::Global(0),
                },
                span: BytecodeSpan { start: 0, end: 1 },
            }],
            terminator: Terminator::Return { value: ValueId(0) },
            exception: None,
        }],
    };
    let write_proc = Procedure {
        id: 2,
        name: "write".into(),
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
                Instruction {
                    result: Some(ValueId(0)),
                    result_type: Some(ValueType::Dynamic),
                    operation: Operation::Load {
                        place: mir::Place::Argument(0),
                    },
                    span: BytecodeSpan { start: 0, end: 1 },
                },
                Instruction {
                    result: None,
                    result_type: None,
                    operation: Operation::Store {
                        place: mir::Place::Global(0),
                        value: ValueId(0),
                    },
                    span: BytecodeSpan { start: 1, end: 2 },
                },
            ],
            terminator: Terminator::Return { value: ValueId(0) },
            exception: None,
        }],
    };
    let runtime = MetadataRuntime::from_program(&program).unwrap();
    let mut vm = EcsVm::with_runtime(
        mir::Module {
            procedures: vec![proxy_proc, read_proc, write_proc],
            global_count: 1,
            ..Default::default()
        },
        runtime,
    )
    .unwrap();
    let DmValue::AssociativeList(first) = vm.invoke(0, vec![]).unwrap() else {
        panic!()
    };
    let DmValue::AssociativeList(second) = vm.invoke(0, vec![]).unwrap() else {
        panic!()
    };
    assert_eq!(first.identity(), second.identity());
    assert_eq!(first.values(), vec![DmValue::String("score".into())]);
    vm.set_full_native_enabled(true);
    first
        .set(DmValue::String("score".into()), DmValue::Number(7.0))
        .unwrap();
    assert_eq!(vm.invoke(1, vec![]).unwrap(), DmValue::Number(7.0));
    vm.invoke(2, vec![DmValue::Number(9.0)]).unwrap();
    assert_eq!(
        second.get(&DmValue::String("score".into())),
        DmValue::Number(9.0)
    );
    assert_eq!(vm.native_activation_counts(), (2, 0));
}

#[test]
fn object_vars_is_stable_live_and_copy_is_detached_snapshot() {
    let program = fixture();
    let runtime = MetadataRuntime::from_program(&program).unwrap();
    let mut vm = EcsVm::with_runtime(
        mir::Module {
            type_count: 2,
            global_count: 8,
            ..Default::default()
        },
        runtime,
    )
    .unwrap();
    let object = vm.allocate(1).unwrap();
    let first = vm.load_field(object, "vars").unwrap();
    let second = vm.load_field(object, "vars").unwrap();
    let DmValue::AssociativeList(first_list) = &first else {
        panic!()
    };
    let DmValue::AssociativeList(second_list) = &second else {
        panic!()
    };
    assert_eq!(first_list.identity(), second_list.identity());
    assert_eq!(
        first_list.values(),
        vec![
            DmValue::String("child".into()),
            DmValue::String("name".into()),
            DmValue::String("shared".into()),
            DmValue::String("static_cache".into()),
            DmValue::String("vars".into())
        ]
    );
    assert_eq!(first_list.len(), 5);
    assert_eq!(
        vm.load_index(&first, &DmValue::String("static_cache".into()))
            .unwrap(),
        DmValue::Null
    );
    vm.store_index(
        &first,
        DmValue::String("static_cache".into()),
        DmValue::Number(17.0),
    )
    .unwrap();
    assert_eq!(vm.load_global(7).unwrap(), DmValue::Number(17.0));
    vm.store_index(
        &first,
        DmValue::String("name".into()),
        DmValue::String("through-vars".into()),
    )
    .unwrap();
    assert_eq!(
        vm.load_field(object, "name").unwrap(),
        DmValue::String("through-vars".into())
    );
    vm.store_field(object, "shared", DmValue::Number(42.0))
        .unwrap();
    assert_eq!(
        vm.load_index(&second, &DmValue::String("shared".into()))
            .unwrap(),
        DmValue::Number(42.0)
    );
    let copy = vm.copy_list(&first).unwrap();
    vm.store_index(
        &copy,
        DmValue::String("name".into()),
        DmValue::String("snapshot-only".into()),
    )
    .unwrap();
    assert_eq!(
        vm.load_field(object, "name").unwrap(),
        DmValue::String("through-vars".into())
    );
}

#[test]
fn external_native_registry_is_explicit_and_unknown_symbols_fail_closed() {
    let program = fixture();
    let unconfigured = MetadataRuntime::from_program(&program).unwrap();
    let mut world = bevy_ecs::world::World::new();
    assert!(
        unconfigured
            .external_call(&mut world, "rust_g64", "get_version", vec![])
            .unwrap_err()
            .to_string()
            .contains("not configured")
    );

    let configured = MetadataRuntime::from_program(&program)
        .unwrap()
        .with_external_project_root(env!("CARGO_MANIFEST_DIR"))
        .unwrap();
    let version = configured
        .external_call(&mut world, "rust_g64", "get_version", vec![])
        .unwrap();
    assert!(matches!(version, DmValue::String(value) if !value.is_empty()));
    assert!(
        configured
            .external_call(&mut world, "rust_g64", "definitely_unknown", vec![])
            .unwrap_err()
            .to_string()
            .contains("unsupported external native symbol")
    );
    assert_eq!(configured.external_call_events().len(), 2);
    assert!(
        configured
            .external_call_events()
            .iter()
            .all(|event| !event.used_fallback)
    );
}

#[test]
fn missing_external_fallback_is_explicit_and_observable() {
    let runtime = MetadataRuntime::from_program(&fixture())
        .unwrap()
        .with_missing_external_fallback();
    let mut world = bevy_ecs::world::World::new();
    assert_eq!(
        runtime
            .external_call(&mut world, "verdigris", "byond:hook_init_ffi", vec![])
            .unwrap(),
        DmValue::Null
    );
    let events = runtime.external_call_events();
    assert_eq!(events.len(), 1);
    assert!(events[0].used_fallback);

    let hosted = MetadataRuntime::from_program(&fixture())
        .unwrap()
        .with_external_project_root(env!("CARGO_MANIFEST_DIR"))
        .unwrap()
        .with_missing_external_fallback();
    assert_eq!(
        hosted
            .external_call(&mut world, "rust_g64", "not_in_the_safe_adapter", vec![],)
            .unwrap(),
        DmValue::Null
    );
    assert!(hosted.external_call_events()[0].used_fallback);
}

#[derive(bevy_ecs::prelude::Resource, Default)]
struct NativeAccumulator(f64);

#[test]
fn bevy_external_native_receives_typed_values_and_mutates_world() {
    let runtime = MetadataRuntime::from_program(&fixture())
        .unwrap()
        .with_bevy_external_native(
            "verdigris",
            "byond:test_ffi",
            1,
            1,
            |_, world, arguments| {
                let DmValue::Number(value) = arguments[0] else {
                    return Err(rustydream_ecs::EcsVmError::ExpectedNumber);
                };
                world.resource_mut::<NativeAccumulator>().0 += value;
                Ok(DmValue::Number(value * 2.0))
            },
        )
        .unwrap();
    let mut world = bevy_ecs::world::World::new();
    world.insert_resource(NativeAccumulator::default());
    assert_eq!(
        runtime
            .external_call(
                &mut world,
                "verdigris",
                "byond:test_ffi",
                vec![DmValue::Number(21.0)],
            )
            .unwrap(),
        DmValue::Number(42.0)
    );
    assert_eq!(world.resource::<NativeAccumulator>().0, 21.0);
    assert!(!runtime.external_call_events()[0].used_fallback);
    assert!(
        runtime
            .clone()
            .with_bevy_external_native("verdigris", "byond:test_ffi", 0, 0, |_, _, _| {
                Ok(DmValue::Null)
            })
            .err()
            .unwrap()
            .to_string()
            .contains("duplicate")
    );
}

#[test]
fn external_call_target_keeps_runtime_arguments_separate_from_library_and_symbol() {
    let program = fixture();
    let runtime = MetadataRuntime::from_program(&program)
        .unwrap()
        .with_external_project_root(env!("CARGO_MANIFEST_DIR"))
        .unwrap();
    let procedure = Procedure {
        id: 77,
        name: "external_version".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![
                Instruction {
                    result: Some(ValueId(0)),
                    result_type: Some(ValueType::String),
                    operation: Operation::Constant {
                        value: ConstantValue::String(0),
                    },
                    span: BytecodeSpan { start: 0, end: 1 },
                },
                Instruction {
                    result: Some(ValueId(1)),
                    result_type: Some(ValueType::String),
                    operation: Operation::Constant {
                        value: ConstantValue::String(1),
                    },
                    span: BytecodeSpan { start: 1, end: 2 },
                },
                Instruction {
                    result: Some(ValueId(2)),
                    result_type: Some(ValueType::Dynamic),
                    operation: Operation::Call {
                        target: CallTarget::External {
                            library: ValueId(0),
                            symbol: ValueId(1),
                        },
                        arguments: CallArguments::None,
                    },
                    span: BytecodeSpan { start: 2, end: 3 },
                },
            ],
            terminator: Terminator::Return { value: ValueId(2) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::with_runtime(
        mir::Module {
            strings: vec!["rust_g64".into(), "get_version".into()],
            procedures: vec![procedure],
            ..Default::default()
        },
        runtime,
    )
    .unwrap();
    assert!(matches!(vm.invoke(77, vec![]).unwrap(), DmValue::String(value) if !value.is_empty()));
}

#[test]
fn ordinary_datum_underlays_field_is_not_treated_as_atom_appearance_storage() {
    let mut program = fixture();
    program.types[1]
        .variables
        .insert("underlays".into(), Constant::Null);
    let runtime = MetadataRuntime::from_program(&program).unwrap();
    let mut vm = EcsVm::with_runtime(
        mir::Module {
            type_count: 2,
            ..Default::default()
        },
        runtime,
    )
    .unwrap();
    let datum = vm.allocate(1).unwrap();
    let list = DmValue::list(vec![DmValue::String("kept".into())]);
    vm.store_field(datum, "underlays", list.clone()).unwrap();
    assert_eq!(vm.load_field(datum, "underlays").unwrap(), list);
}

#[test]
fn subtype_without_own_initializer_uses_nearest_ancestor_initializer() {
    let mut program = fixture();
    program.types[0].init_procedure = Some(99);
    program.types[1].init_procedure = None;
    let runtime = MetadataRuntime::from_program(&program).unwrap();
    assert_eq!(runtime.initializer(1), Some(99));
}
