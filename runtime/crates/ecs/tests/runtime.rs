use bevy_ecs::prelude::*;
use rustydream_ecs::{
    DmIdentity, DmValue, EcsVm, EcsVmError, GeneratedRuntime, SemanticField, constant_value,
};
use rustydream_ir::Constant;
use rustydream_ir::mir::{
    self, BasicBlock, BlockId, BytecodeSpan, CallArguments, ConstantValue, Instruction, Operation,
    ParameterMetadata, Place, Procedure, Terminator, ValueId, ValueType,
};
use rustydream_native_core::{ResolvedTypeQuery, TypeQuery};

#[derive(Component, Clone, Debug, PartialEq)]
struct DatumLayer {
    name: DmValue,
}

#[derive(Component, Clone, Debug, PartialEq)]
struct ChildLayer {
    health: DmValue,
}

#[derive(Component)]
struct SemanticLayer {
    loc: DmValue,
    writes: usize,
}

struct TestRuntime;

#[derive(Resource, Default)]
struct AppearanceDirty(usize);
struct AppearanceRuntime;
impl GeneratedRuntime for AppearanceRuntime {
    fn initialize_entity(
        &self,
        world: &mut World,
        entity: Entity,
        type_id: u32,
    ) -> Result<(), EcsVmError> {
        if type_id != 1 {
            return Err(EcsVmError::UnknownType(type_id));
        }
        if !world.contains_resource::<AppearanceDirty>() {
            world.insert_resource(AppearanceDirty::default());
        }
        let _ = entity;
        Ok(())
    }
    fn load_field(&self, _: &World, _: Entity, name: &str) -> Result<DmValue, EcsVmError> {
        Err(EcsVmError::UnknownField(name.into()))
    }
    fn store_field(
        &self,
        _: &mut World,
        _: Entity,
        name: &str,
        _: DmValue,
    ) -> Result<(), EcsVmError> {
        Err(EcsVmError::UnknownField(name.into()))
    }
    fn is_subtype(&self, type_id: u32, expected: u32) -> bool {
        type_id == expected
    }
    fn resolve_type_query(&self, query: &TypeQuery) -> ResolvedTypeQuery {
        match query {
            TypeQuery::Path(path) if path == "/atom" => ResolvedTypeQuery::Type(1),
            TypeQuery::Type(id) | TypeQuery::Object(id) => ResolvedTypeQuery::Type(*id),
            _ => ResolvedTypeQuery::Ignored,
        }
    }
    fn mark_appearance_dirty(&self, world: &mut World, _: Entity) {
        world.resource_mut::<AppearanceDirty>().0 += 1;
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
fn appearance_lists_keep_identity_and_flush_mutation_dirty_hooks() {
    let procedure = Procedure {
        id: 0,
        name: "tick".into(),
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
                span: BytecodeSpan { start: 0, end: 1 },
            }],
            terminator: Terminator::Return { value: ValueId(0) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::with_runtime(
        mir::Module {
            procedures: vec![procedure],
            type_count: 2,
            ..Default::default()
        },
        AppearanceRuntime,
    )
    .unwrap();
    let atom = vm.allocate(1).unwrap();
    let DmValue::List(first) = vm.load_field(atom, "overlays").unwrap() else {
        panic!()
    };
    let DmValue::List(alias) = vm.load_field(atom, "overlays").unwrap() else {
        panic!()
    };
    assert_eq!(first.identity(), alias.identity());
    first
        .set(DmValue::Number(1.0), DmValue::String("glow".into()))
        .unwrap();
    assert_eq!(vm.world().resource::<AppearanceDirty>().0, 0);
    vm.invoke(0, vec![]).unwrap();
    assert_eq!(vm.world().resource::<AppearanceDirty>().0, 1);
    assert_eq!(
        alias.get(&DmValue::Number(1.0)),
        DmValue::String("glow".into())
    );
    vm.store_field(
        atom,
        "underlays",
        DmValue::list(vec![DmValue::String("shadow".into())]),
    )
    .unwrap();
    assert_eq!(vm.world().resource::<AppearanceDirty>().0, 2);
}

impl GeneratedRuntime for TestRuntime {
    fn initialize_entity(
        &self,
        world: &mut World,
        entity: Entity,
        type_id: u32,
    ) -> Result<(), EcsVmError> {
        let mut entity = world.entity_mut(entity);
        entity.insert(DatumLayer {
            name: DmValue::String("datum".into()),
        });
        entity.insert(SemanticLayer {
            loc: DmValue::Null,
            writes: 0,
        });
        if type_id == 2 {
            entity.insert(ChildLayer {
                health: DmValue::Number(100.0),
            });
        } else if type_id != 1 {
            return Err(EcsVmError::UnknownType(type_id));
        }
        Ok(())
    }

    fn load_field(&self, world: &World, entity: Entity, name: &str) -> Result<DmValue, EcsVmError> {
        match name {
            "name" => world.get::<DatumLayer>(entity).map(|v| v.name.clone()),
            "health" => world.get::<ChildLayer>(entity).map(|v| v.health.clone()),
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
            "name" => world
                .get_mut::<DatumLayer>(entity)
                .map(|mut v| v.name = value),
            "health" => world
                .get_mut::<ChildLayer>(entity)
                .map(|mut v| v.health = value),
            _ => None,
        }
        .ok_or_else(|| EcsVmError::UnknownField(name.into()))
    }

    fn is_subtype(&self, type_id: u32, expected: u32) -> bool {
        type_id == expected || (type_id == 2 && expected == 1)
    }

    fn resolve_proc(&self, type_id: u32, name: &str, override_index: usize) -> Option<u32> {
        (type_id == 2 && name == "foo").then_some(if override_index == 0 { 2 } else { 1 })
    }

    fn initial_field(&self, type_id: u32, name: &str) -> Option<DmValue> {
        (type_id == 2 && name == "icon").then_some(DmValue::Resource(7))
    }

    fn semantic_field(&self, _: u32, name: &str) -> Option<SemanticField> {
        (name == "loc").then_some(SemanticField::Loc)
    }

    fn load_semantic_field(
        &self,
        world: &World,
        entity: Entity,
        _: SemanticField,
        _: &str,
    ) -> Result<DmValue, EcsVmError> {
        Ok(world
            .get::<SemanticLayer>(entity)
            .ok_or(EcsVmError::InvalidEntity(entity))?
            .loc
            .clone())
    }

    fn store_semantic_field(
        &self,
        world: &mut World,
        entity: Entity,
        _: SemanticField,
        _: &str,
        value: DmValue,
    ) -> Result<(), EcsVmError> {
        let mut layer = world
            .get_mut::<SemanticLayer>(entity)
            .ok_or(EcsVmError::InvalidEntity(entity))?;
        layer.loc = value;
        layer.writes += 1;
        Ok(())
    }

    fn transition_entity(
        &self,
        world: &mut World,
        entity: Entity,
        from: u32,
        to: u32,
    ) -> Result<(), EcsVmError> {
        match (from, to) {
            (1, 2) => {
                world.entity_mut(entity).insert(ChildLayer {
                    health: DmValue::Number(100.0),
                });
            }
            (2, 1) => {
                world.entity_mut(entity).remove::<ChildLayer>();
            }
            (same, target) if same == target => {}
            _ => return Err(EcsVmError::UnknownType(to)),
        }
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

fn field_module() -> mir::Module {
    mir::Module {
        strings: vec!["health".into()],
        procedures: vec![Procedure {
            id: 0,
            name: "field_round_trip".into(),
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
                    instruction(
                        Some(0),
                        Operation::Load {
                            place: Place::Argument(0),
                        },
                    ),
                    instruction(
                        Some(1),
                        Operation::Constant {
                            value: ConstantValue::Number(42.0),
                        },
                    ),
                    instruction(
                        None,
                        Operation::Store {
                            place: Place::Field {
                                object: ValueId(0),
                                name: 0,
                            },
                            value: ValueId(1),
                        },
                    ),
                    instruction(
                        Some(2),
                        Operation::Load {
                            place: Place::Field {
                                object: ValueId(0),
                                name: 0,
                            },
                        },
                    ),
                ],
                terminator: Terminator::Return { value: ValueId(2) },
                exception: None,
            }],
        }],
        ..Default::default()
    }
}

#[test]
fn dereference_field_on_a_type_path_reads_the_compiled_initial_value() {
    let procedure = Procedure {
        id: 0,
        name: "type_initial_field".into(),
        argument_count: 0,
        parameters: Vec::new(),
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: Vec::new(),
            instructions: vec![
                instruction(
                    Some(0),
                    Operation::Constant {
                        value: ConstantValue::Type(2),
                    },
                ),
                instruction(
                    Some(1),
                    Operation::OpenDream {
                        opcode: 0x68,
                        operands: vec![rustydream_ir::mir::OpenDreamOperand::String(0)],
                        inputs: vec![ValueId(0)],
                        output_count: 1,
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(1) },
            exception: None,
        }],
    };
    let mut vm = EcsVm::with_runtime(
        mir::Module {
            strings: vec!["icon".into()],
            procedures: vec![procedure],
            type_count: 3,
            ..Default::default()
        },
        TestRuntime,
    )
    .unwrap();
    assert_eq!(vm.invoke(0, Vec::new()).unwrap(), DmValue::Resource(7));
}

#[test]
fn allocation_subtyping_and_type_transitions_use_generated_runtime() {
    let mut vm = EcsVm::with_runtime(mir::Module::default(), TestRuntime).unwrap();
    let entity = vm.allocate(1).unwrap();
    assert!(vm.world().get::<DatumLayer>(entity).is_some());
    assert!(vm.is_subtype(entity, 1).unwrap());
    assert!(!vm.is_subtype(entity, 2).unwrap());

    vm.change_type(entity, 2).unwrap();
    assert_eq!(vm.world().get::<DmIdentity>(entity).unwrap().type_id, 2);
    assert!(vm.world().get::<ChildLayer>(entity).is_some());
    assert!(vm.is_subtype(entity, 1).unwrap());

    vm.change_type(entity, 1).unwrap();
    assert!(vm.world().get::<ChildLayer>(entity).is_none());
}

#[test]
fn mir_field_load_and_store_dispatch_to_generated_components() {
    let mut vm = EcsVm::with_runtime(field_module(), TestRuntime).unwrap();
    vm.set_full_native_enabled(true);
    let entity = vm.allocate(2).unwrap();
    assert_eq!(
        vm.invoke(0, vec![DmValue::Entity(entity)]).unwrap(),
        DmValue::Number(42.0)
    );
    assert_eq!(
        vm.load_field(entity, "health").unwrap(),
        DmValue::Number(42.0)
    );
    assert_eq!(vm.native_activation_counts(), (1, 0));
}

#[test]
fn field_increment_uses_hooks_and_preserves_pre_post_results() {
    let make = |id, opcode| Procedure {
        id,
        name: format!("increment_{opcode:02x}"),
        argument_count: 1,
        parameters: vec![ParameterMetadata {
            name: "object".into(),
            default: None,
        }],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![
                instruction(
                    Some(0),
                    Operation::Load {
                        place: Place::Argument(0),
                    },
                ),
                Instruction {
                    result: Some(ValueId(1)),
                    result_type: Some(ValueType::Tuple(vec![ValueType::Dynamic])),
                    operation: Operation::OpenDream {
                        opcode,
                        operands: vec![rustydream_ir::mir::OpenDreamOperand::Reference {
                            kind: 12,
                            payload: Some(0),
                        }],
                        inputs: vec![ValueId(0)],
                        output_count: 1,
                    },
                    span: BytecodeSpan { start: 0, end: 1 },
                },
                instruction(
                    Some(2),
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
    let module = mir::Module {
        strings: vec!["health".into()],
        procedures: vec![make(0, 0x56), make(1, 0x62)],
        ..Default::default()
    };
    let mut vm = EcsVm::with_runtime(module, TestRuntime).unwrap();
    let entity = vm.allocate(2).unwrap();
    assert_eq!(
        vm.invoke(0, vec![DmValue::Entity(entity)]).unwrap(),
        DmValue::Number(100.0)
    );
    assert_eq!(
        vm.load_field(entity, "health").unwrap(),
        DmValue::Number(101.0)
    );
    assert_eq!(
        vm.invoke(1, vec![DmValue::Entity(entity)]).unwrap(),
        DmValue::Number(102.0)
    );
    assert_eq!(
        vm.load_field(entity, "health").unwrap(),
        DmValue::Number(102.0)
    );
}

#[test]
fn failed_allocation_and_transition_do_not_publish_invalid_identity() {
    let mut vm = EcsVm::with_runtime(mir::Module::default(), TestRuntime).unwrap();
    assert_eq!(vm.allocate(99), Err(EcsVmError::UnknownType(99)));
    let entity = vm.allocate(1).unwrap();
    assert_eq!(vm.change_type(entity, 99), Err(EcsVmError::UnknownType(99)));
    assert_eq!(vm.world().get::<DmIdentity>(entity).unwrap().type_id, 1);
}

#[test]
fn compiled_defaults_keep_dynamic_constant_kinds() {
    let DmValue::List(list) =
        constant_value(&Constant::List(vec![Constant::Number(1.0), Constant::Null]))
    else {
        panic!("list constant did not produce a DM list")
    };
    assert_eq!(list.values(), vec![DmValue::Number(1.0), DmValue::Null]);
    assert_eq!(
        constant_value(&Constant::TypePath("/mob".into())),
        DmValue::TypePath("/mob".into())
    );
    assert_eq!(
        constant_value(&Constant::Resource("icons/a.dmi".into())),
        DmValue::ResourcePath("icons/a.dmi".into())
    );
}

fn return_number(id: u32, value: f32) -> Procedure {
    Procedure {
        id,
        name: "foo".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![instruction(
                Some(0),
                Operation::Constant {
                    value: ConstantValue::Number(value),
                },
            )],
            terminator: Terminator::Return { value: ValueId(0) },
            exception: None,
        }],
    }
}

#[test]
fn virtual_and_parent_calls_use_generated_dispatch_and_preserve_source() {
    let main = Procedure {
        id: 0,
        name: "main".into(),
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
                instruction(
                    Some(0),
                    Operation::Load {
                        place: Place::Argument(0),
                    },
                ),
                instruction(
                    Some(1),
                    Operation::Call {
                        target: mir::CallTarget::Virtual {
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
    let mut child = return_number(2, 99.0);
    child.blocks[0].instructions = vec![instruction(
        Some(0),
        Operation::Call {
            target: mir::CallTarget::Parent { name: 0 },
            arguments: CallArguments::None,
        },
    )];
    let module = mir::Module {
        strings: vec!["foo".into()],
        procedures: vec![main, return_number(1, 7.0), child],
        ..Default::default()
    };
    let mut vm = EcsVm::with_runtime(module, TestRuntime).unwrap();
    let entity = vm.allocate(2).unwrap();
    assert_eq!(
        vm.invoke(0, vec![DmValue::Entity(entity)]).unwrap(),
        DmValue::Number(7.0)
    );
}

#[test]
fn semantic_fields_cross_hook_boundary_while_regular_fields_stay_direct() {
    let mut vm = EcsVm::with_runtime(mir::Module::default(), TestRuntime).unwrap();
    let entity = vm.allocate(2).unwrap();
    vm.store_field(entity, "health", DmValue::Number(5.0))
        .unwrap();
    vm.store_field(entity, "loc", DmValue::Entity(entity))
        .unwrap();
    assert_eq!(vm.world().get::<SemanticLayer>(entity).unwrap().writes, 1);
    assert_eq!(
        vm.load_field(entity, "loc").unwrap(),
        DmValue::Entity(entity)
    );
}
