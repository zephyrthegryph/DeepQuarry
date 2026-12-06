use rustydream_ecs::{DmValue, EcsVm, FiberState, generate_sharded_type_layers};
use rustydream_ir::mir::{
    self, BasicBlock, BinaryOperation, BlockId, BytecodeSpan, CallArguments, CallTarget,
    ConstantValue, Instruction, Operation, ParameterMetadata, Procedure, Terminator, ValueId,
    ValueType,
};
use rustydream_ir::{Program, TypeDefinition};
use std::collections::BTreeMap;

fn instruction(result: u32, operation: Operation) -> Instruction {
    Instruction {
        result: Some(ValueId(result)),
        result_type: Some(ValueType::Dynamic),
        operation,
        span: BytecodeSpan {
            start: result,
            end: result + 1,
        },
    }
}

#[test]
fn executes_verified_mir_calls_and_arithmetic_as_ecs_fiber() {
    let add = Procedure {
        id: 1,
        name: "add".into(),
        argument_count: 2,
        parameters: vec![
            ParameterMetadata {
                name: "a".into(),
                default: None,
            },
            ParameterMetadata {
                name: "b".into(),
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
                instruction(
                    0,
                    Operation::Load {
                        place: mir::Place::Argument(0),
                    },
                ),
                instruction(
                    1,
                    Operation::Load {
                        place: mir::Place::Argument(1),
                    },
                ),
                instruction(
                    2,
                    Operation::Binary {
                        operation: BinaryOperation::Add,
                        lhs: ValueId(0),
                        rhs: ValueId(1),
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(2) },
            exception: None,
        }],
    };
    let main = Procedure {
        id: 0,
        name: "main".into(),
        argument_count: 0,
        parameters: vec![],
        local_count: 0,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![
                instruction(
                    0,
                    Operation::Constant {
                        value: ConstantValue::Number(20.0),
                    },
                ),
                instruction(
                    1,
                    Operation::Constant {
                        value: ConstantValue::Number(22.0),
                    },
                ),
                instruction(
                    2,
                    Operation::Call {
                        target: CallTarget::Global(1),
                        arguments: CallArguments::Positional(vec![ValueId(0), ValueId(1)]),
                    },
                ),
            ],
            terminator: Terminator::Return { value: ValueId(2) },
            exception: None,
        }],
    };
    let module = mir::Module {
        procedures: vec![main, add],
        ..Default::default()
    };
    let mut vm = EcsVm::new(module).unwrap();
    let fiber = vm.spawn(0).unwrap();
    vm.run_ready();
    assert_eq!(
        vm.fiber_state(fiber),
        Some(&FiberState::Complete(DmValue::Number(42.0)))
    );
}

#[test]
fn generator_emits_one_component_per_type_layer_and_full_bundle_chain() {
    let mut program = Program::default();
    program.types = vec![
        TypeDefinition {
            id: Some(0),
            path: "/datum".into(),
            variables: BTreeMap::from([("tag".into(), rustydream_ir::Constant::Null)]),
            ..Default::default()
        },
        TypeDefinition {
            id: Some(1),
            path: "/atom".into(),
            parent: Some("/datum".into()),
            parent_id: Some(0),
            variables: BTreeMap::from([(
                "name".into(),
                rustydream_ir::Constant::String("atom".into()),
            )]),
            ..Default::default()
        },
        TypeDefinition {
            id: Some(2),
            path: "/atom/movable".into(),
            parent: Some("/atom".into()),
            parent_id: Some(1),
            variables: BTreeMap::from([("anchored".into(), rustydream_ir::Constant::Number(0.0))]),
            ..Default::default()
        },
        TypeDefinition {
            id: Some(3),
            path: "/atom/movable/example".into(),
            parent: Some("/atom/movable".into()),
            parent_id: Some(2),
            variables: BTreeMap::from([(
                "tag".into(),
                rustydream_ir::Constant::String("override".into()),
            )]),
            ..Default::default()
        },
    ];
    let generated = generate_sharded_type_layers(&program);
    assert_eq!(generated.report.type_paths, 4);
    assert_eq!(generated.report.physical_components, 3);
    assert_eq!(generated.report.introduced_fields, 3);
    assert_eq!(generated.report.default_overrides, 1);
    assert_eq!(generated.report.metadata_only_types, 1);
    assert!(generated.files["mod.rs"].contains("pub static TYPE_INFO"));
    assert!(generated.files["mod.rs"].contains("pub fn spawn_type"));
    assert!(
        generated
            .files
            .iter()
            .any(|(name, source)| name != "mod.rs" && source.contains("pub struct C2"))
    );
}
