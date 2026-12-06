use bevy_ecs::prelude::*;
use rustydream_ecs::{DmValue, EcsVm, EcsVmError, GeneratedRuntime};
use rustydream_ir::mir::{
    self, BasicBlock, BlockId, BytecodeSpan, ConstantValue, Instruction, OpenDreamOperand,
    Operation, ParameterMetadata, Place, Procedure, Terminator, ValueId, ValueType,
};
use rustydream_native_core::{ResolvedTypeQuery, TypeQuery};
use rustydream_savefile::{Savefile, SavefileLimits};

const SAVEFILE_TYPE: u32 = 1;

struct SavefileTypes;

impl GeneratedRuntime for SavefileTypes {
    fn initialize_entity(
        &self,
        _world: &mut World,
        _entity: Entity,
        type_id: u32,
    ) -> Result<(), EcsVmError> {
        (type_id == SAVEFILE_TYPE)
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

    fn resolve_type_query(&self, query: &TypeQuery) -> ResolvedTypeQuery {
        match query {
            TypeQuery::Path(path) if path == "/savefile" => ResolvedTypeQuery::Type(SAVEFILE_TYPE),
            TypeQuery::Type(SAVEFILE_TYPE) | TypeQuery::Object(SAVEFILE_TYPE) => {
                ResolvedTypeQuery::Type(SAVEFILE_TYPE)
            }
            _ => ResolvedTypeQuery::Ignored,
        }
    }

    // If ordinary New is accidentally scheduled, construction will fail with
    // UnknownProcedure(99); successful construction proves host suppression.
    fn resolve_proc(&self, type_id: u32, name: &str, override_index: usize) -> Option<u32> {
        (type_id == SAVEFILE_TYPE && name == "New" && override_index == 0).then_some(99)
    }

    fn type_path(&self, type_id: u32) -> Option<String> {
        (type_id == SAVEFILE_TYPE).then(|| "/savefile".into())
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

fn instruction(result: Option<u32>, operation: Operation) -> Instruction {
    Instruction {
        result: result.map(ValueId),
        result_type: result.map(|_| ValueType::Dynamic),
        operation,
        span: BytecodeSpan { start: 0, end: 1 },
    }
}

fn procedure(
    id: u32,
    argument_count: u16,
    local_count: u16,
    instructions: Vec<Instruction>,
    result: u32,
) -> Procedure {
    Procedure {
        id,
        name: format!("savefile_test_{id}"),
        argument_count,
        parameters: (0..argument_count)
            .map(|index| ParameterMetadata {
                name: format!("argument_{index}"),
                default: None,
            })
            .collect(),
        local_count,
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

fn module() -> mir::Module {
    let construct = procedure(
        0,
        0,
        0,
        vec![
            instruction(
                Some(0),
                Operation::Constant {
                    value: ConstantValue::String(0),
                },
            ),
            instruction(
                Some(1),
                Operation::Constant {
                    value: ConstantValue::Null,
                },
            ),
            instruction(
                Some(2),
                Operation::Constant {
                    value: ConstantValue::Type(SAVEFILE_TYPE),
                },
            ),
            instruction(
                Some(3),
                Operation::OpenDream {
                    opcode: 0x2e,
                    operands: vec![],
                    inputs: vec![ValueId(0), ValueId(1), ValueId(2)],
                    output_count: 1,
                },
            ),
        ],
        3,
    );
    let indexed_output = procedure(
        1,
        2,
        0,
        vec![
            instruction(
                Some(0),
                Operation::Load {
                    place: Place::Argument(0),
                },
            ),
            instruction(
                Some(1),
                Operation::Constant {
                    value: ConstantValue::String(1),
                },
            ),
            instruction(
                Some(2),
                Operation::Load {
                    place: Place::Argument(1),
                },
            ),
            instruction(
                None,
                Operation::OpenDream {
                    opcode: 0x4e,
                    operands: vec![OpenDreamOperand::Reference {
                        kind: 7,
                        payload: None,
                    }],
                    inputs: vec![ValueId(0), ValueId(1), ValueId(2)],
                    output_count: 0,
                },
            ),
            instruction(
                Some(3),
                Operation::Constant {
                    value: ConstantValue::Null,
                },
            ),
        ],
        3,
    );
    let indexed_input = procedure(
        2,
        1,
        1,
        vec![
            instruction(
                Some(0),
                Operation::Load {
                    place: Place::Argument(0),
                },
            ),
            instruction(
                Some(1),
                Operation::Constant {
                    value: ConstantValue::String(1),
                },
            ),
            instruction(
                None,
                Operation::OpenDream {
                    opcode: 0x1c,
                    operands: vec![
                        OpenDreamOperand::Reference {
                            kind: 7,
                            payload: None,
                        },
                        OpenDreamOperand::Reference {
                            kind: 9,
                            payload: Some(0),
                        },
                    ],
                    inputs: vec![ValueId(0), ValueId(1)],
                    output_count: 0,
                },
            ),
            instruction(
                Some(2),
                Operation::Load {
                    place: Place::Local(0),
                },
            ),
        ],
        2,
    );
    let current_output = procedure(
        3,
        2,
        0,
        vec![
            instruction(
                Some(0),
                Operation::Load {
                    place: Place::Argument(0),
                },
            ),
            instruction(
                Some(1),
                Operation::Load {
                    place: Place::Argument(1),
                },
            ),
            instruction(
                None,
                Operation::OpenDream {
                    opcode: 0x4d,
                    operands: vec![],
                    inputs: vec![ValueId(0), ValueId(1)],
                    output_count: 0,
                },
            ),
            instruction(
                Some(2),
                Operation::Constant {
                    value: ConstantValue::Null,
                },
            ),
        ],
        2,
    );
    let current_input = procedure(
        4,
        1,
        1,
        vec![
            instruction(
                None,
                Operation::OpenDream {
                    opcode: 0x1c,
                    operands: vec![
                        OpenDreamOperand::Reference {
                            kind: 8,
                            payload: Some(0),
                        },
                        OpenDreamOperand::Reference {
                            kind: 9,
                            payload: Some(0),
                        },
                    ],
                    inputs: vec![],
                    output_count: 0,
                },
            ),
            instruction(
                Some(0),
                Operation::Load {
                    place: Place::Local(0),
                },
            ),
        ],
        0,
    );
    mir::Module {
        strings: vec!["state.sav".into(), "score".into()],
        global_count: 0,
        type_count: 2,
        procedures: vec![
            construct,
            indexed_output,
            indexed_input,
            current_output,
            current_input,
        ],
        ..Default::default()
    }
}

fn named_handle(vm: &mut EcsVm) -> Entity {
    let DmValue::Entity(entity) = vm.invoke(0, vec![]).unwrap() else {
        panic!("savefile construction did not return an entity")
    };
    entity
}

#[test]
fn host_construction_skips_new_and_named_handles_share_pending_state() {
    let root = tempfile::tempdir().unwrap();
    let mut vm = EcsVm::with_runtime(module(), SavefileTypes).unwrap();
    vm.set_savefile_root(root.path()).unwrap();
    let first = named_handle(&mut vm);
    let second = named_handle(&mut vm);

    assert_eq!(
        vm.load_field(first, "name").unwrap(),
        DmValue::String("state.sav".into())
    );
    vm.store_index(
        &DmValue::Entity(first),
        DmValue::String("score".into()),
        DmValue::Number(42.5),
    )
    .unwrap();
    assert_eq!(
        vm.load_index(&DmValue::Entity(second), &DmValue::String("score".into()))
            .unwrap(),
        DmValue::Number(42.5)
    );
}

#[test]
fn live_fields_and_dir_proxy_follow_per_handle_navigation() {
    let root = tempfile::tempdir().unwrap();
    let mut vm = EcsVm::with_runtime(module(), SavefileTypes).unwrap();
    vm.set_savefile_root(root.path()).unwrap();
    let first = named_handle(&mut vm);
    let second = named_handle(&mut vm);
    let DmValue::List(dir) = vm.load_field(second, "dir").unwrap() else {
        panic!("savefile.dir is not a list proxy")
    };

    vm.store_index(
        &DmValue::Entity(first),
        DmValue::String("players/alice".into()),
        DmValue::String("ready".into()),
    )
    .unwrap();
    assert_eq!(dir.values(), vec![DmValue::String("players".into())]);
    vm.store_field(first, "cd", DmValue::String("/players".into()))
        .unwrap();
    assert_eq!(
        vm.load_field(first, "cd").unwrap(),
        DmValue::String("/players/".into())
    );
    assert_eq!(
        vm.load_field(second, "cd").unwrap(),
        DmValue::String("/".into())
    );
    assert_eq!(vm.load_field(first, "eof").unwrap(), DmValue::Number(0.0));
}

#[test]
fn output_and_input_opcodes_cover_indexed_and_current_node_forms() {
    let root = tempfile::tempdir().unwrap();
    let mut vm = EcsVm::with_runtime(module(), SavefileTypes).unwrap();
    vm.set_savefile_root(root.path()).unwrap();
    let handle = named_handle(&mut vm);

    vm.invoke(1, vec![DmValue::Entity(handle), DmValue::Number(17.25)])
        .unwrap();
    assert_eq!(
        vm.invoke(2, vec![DmValue::Entity(handle)]).unwrap(),
        DmValue::Number(17.25)
    );
    vm.invoke(
        3,
        vec![DmValue::Entity(handle), DmValue::String("current".into())],
    )
    .unwrap();
    assert_eq!(
        vm.invoke(4, vec![DmValue::Entity(handle)]).unwrap(),
        DmValue::String("current".into())
    );
    assert_eq!(vm.load_field(handle, "eof").unwrap(), DmValue::Number(1.0));
    vm.store_field(handle, "cd", DmValue::String(".".into()))
        .unwrap();
    assert_eq!(vm.load_field(handle, "eof").unwrap(), DmValue::Number(0.0));
}

#[test]
fn associative_null_round_trips_and_object_snapshot_fails_explicitly() {
    let root = tempfile::tempdir().unwrap();
    let mut vm = EcsVm::with_runtime(module(), SavefileTypes).unwrap();
    vm.set_savefile_root(root.path()).unwrap();
    let handle = named_handle(&mut vm);
    let assoc = DmValue::associative_list(vec![(DmValue::String("present".into()), DmValue::Null)]);
    vm.store_index(
        &DmValue::Entity(handle),
        DmValue::String("assoc".into()),
        assoc,
    )
    .unwrap();
    let DmValue::AssociativeList(round_trip) = vm
        .load_index(&DmValue::Entity(handle), &DmValue::String("assoc".into()))
        .unwrap()
    else {
        panic!("assoc list category was lost")
    };
    assert_eq!(
        round_trip.get(&DmValue::String("present".into())),
        DmValue::Null
    );

    let object = vm.allocate(SAVEFILE_TYPE).unwrap();
    let error = vm
        .store_index(
            &DmValue::Entity(handle),
            DmValue::String("object".into()),
            DmValue::Entity(object),
        )
        .unwrap_err();
    assert!(error.to_string().contains("Write(savefile)"));
}

#[test]
fn sandbox_rejects_parent_traversal_before_creating_a_host_handle() {
    let root = tempfile::tempdir().unwrap();
    let mut bad = module();
    bad.strings[0] = "../escape.sav".into();
    let mut vm = EcsVm::with_runtime(bad, SavefileTypes).unwrap();
    vm.set_savefile_root(root.path()).unwrap();
    let error = vm.invoke(0, vec![]).unwrap_err();
    assert!(matches!(error, EcsVmError::Savefile(_)));
    assert!(!root.path().parent().unwrap().join("escape.sav").exists());
}

#[test]
fn migrated_sidecar_is_used_without_overwriting_a_byond_binary() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("state.sav");
    let original = [0x10, 0x00, 0x00, 0x00, 0x01];
    std::fs::write(&source, original).unwrap();
    let mut sidecar = Savefile::open(
        root.path(),
        "state.sav.rustydream.json",
        SavefileLimits::default(),
    )
    .unwrap();
    sidecar.import_byond_export_text("base\n").unwrap();
    sidecar.flush().unwrap();

    let mut vm = EcsVm::with_runtime(module(), SavefileTypes).unwrap();
    vm.set_savefile_root(root.path()).unwrap();
    let handle = named_handle(&mut vm);
    let DmValue::List(dir) = vm.load_field(handle, "dir").unwrap() else {
        panic!("savefile.dir was not a list")
    };
    assert_eq!(dir.values(), vec![DmValue::String("base".into())]);
    assert_eq!(std::fs::read(source).unwrap(), original);
}

#[test]
fn byond_binary_without_sidecar_creates_one_without_overwriting_source() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("state.sav");
    let original = [0x10, 0x00, 0x00, 0x00, 0x01];
    std::fs::write(&source, original).unwrap();

    let mut vm = EcsVm::with_runtime(module(), SavefileTypes).unwrap();
    vm.set_savefile_root(root.path()).unwrap();
    let handle = named_handle(&mut vm);
    vm.store_index(
        &DmValue::Entity(handle),
        DmValue::String("probe".into()),
        DmValue::Number(1.0),
    )
    .unwrap();
    vm.delete(handle).unwrap();

    assert_eq!(std::fs::read(source).unwrap(), original);
    assert!(root.path().join("state.sav.rustydream.json").is_file());
}
