use rustydream_compiler_opendream::translate_slice;
use rustydream_engine::Engine;
use rustydream_ir::{Constant, Instruction, Procedure, Program, TypeDefinition};
use rustydream_vm::{FiberState, Value};
use rustydream_world::WorldDelta;
use serde_json::json;

fn instruction(opcode: &str, operands: Vec<serde_json::Value>) -> Instruction {
    Instruction {
        opcode: opcode.into(),
        operands,
    }
}

#[test]
fn world_atoms_receive_inherited_ir_type_defaults() {
    let mut base = TypeDefinition {
        id: Some(1),
        path: "/atom".into(),
        ..TypeDefinition::default()
    };
    base.variables
        .insert("density".into(), Constant::Number(1.));
    let child = TypeDefinition {
        id: Some(2),
        parent_id: Some(1),
        path: "/atom/item".into(),
        ..TypeDefinition::default()
    };
    let procedure = Procedure {
        id: 0,
        name: "spawn".into(),
        instructions: vec![
            instruction(
                "push_const",
                vec![constant(Constant::String("/atom/item".into()))],
            ),
            instruction("host_call", vec![json!("atom_spawn"), json!(1)]),
            instruction("return", vec![]),
        ],
        ..Procedure::default()
    };
    let mut engine = Engine::new(Program {
        types: vec![base, child],
        procedures: vec![procedure],
        ..Program::default()
    });
    engine.start().unwrap();
    engine.spawn(0, vec![]).unwrap();
    engine.step_tick().unwrap();
    let atom = engine.world().atoms().next().unwrap();
    assert_eq!(atom.vars.get("density"), Some(&Constant::Number(1.)));
}

#[test]
fn unsupported_and_wrong_arity_host_operations_fail_explicitly() {
    for (name, argc) in [("browse", 0), ("output", 1)] {
        let mut instructions = vec![];
        if argc == 1 {
            instructions.push(instruction("push_const", vec![constant(Constant::Null)]));
        }
        instructions.push(instruction("host_call", vec![json!(name), json!(argc)]));
        let procedure = Procedure {
            id: 0,
            name: "bad_host".into(),
            instructions,
            ..Procedure::default()
        };
        let mut engine = Engine::new(Program {
            procedures: vec![procedure],
            ..Program::default()
        });
        engine.start().unwrap();
        let fiber = engine.spawn(0, vec![]).unwrap();
        engine.step_tick().unwrap();
        assert!(
            matches!(&engine.vm().fiber(fiber).unwrap().state,FiberState::Failed(rustydream_vm::VmError::HostError(message)) if message.contains(if name=="browse"{"unsupported"}else{"expects 2"}))
        );
    }
}

#[test]
fn validated_spatial_builtins_use_world_positions() {
    let procedure = Procedure {
        id: 0,
        name: "direction".into(),
        parameters: vec!["a".into(), "b".into()],
        instructions: vec![
            instruction("load_arg", vec![json!(0)]),
            instruction("load_arg", vec![json!(1)]),
            instruction("host_call", vec![json!("get_dir"), json!(2)]),
            instruction("return", vec![]),
        ],
        ..Procedure::default()
    };
    let mut engine = Engine::new(Program {
        procedures: vec![procedure],
        ..Program::default()
    });
    let a = engine
        .world_mut()
        .spawn_atom("/atom", Some(rustydream_world::Position::new(1, 1, 1)));
    let b = engine
        .world_mut()
        .spawn_atom("/atom", Some(rustydream_world::Position::new(2, 2, 1)));
    engine.start().unwrap();
    let fiber = engine
        .spawn(
            0,
            vec![
                Value::Reference(rustydream_vm::Reference(a.0)),
                Value::Reference(rustydream_vm::Reference(b.0)),
            ],
        )
        .unwrap();
    engine.step_tick().unwrap();
    assert_eq!(
        engine.vm().fiber(fiber).unwrap().state,
        FiberState::Complete(Value::Number(5.))
    );
}
fn constant(value: Constant) -> serde_json::Value {
    serde_json::to_value(value).unwrap()
}

#[test]
fn lowered_program_drives_targeted_output_and_atom_mutation() {
    let mut program = translate_slice(include_bytes!(
        "../../compiler-opendream/tests/fixtures/arithmetic.json"
    ))
    .unwrap();
    let procedure = &mut program.procedures[0];
    // Keep the captured compiler's lowered `return 42` value, then exercise the
    // semantic host boundary with values a compiler lowering can emit.
    procedure.instructions.pop();
    procedure.instructions.extend([
        instruction(
            "push_const",
            vec![constant(Constant::String("/mob/player".into()))],
        ),
        instruction("host_call", vec![json!("atom_spawn"), json!(1)]),
        instruction(
            "push_const",
            vec![constant(Constant::String("health".into()))],
        ),
        instruction("push_const", vec![constant(Constant::Number(42.))]),
        instruction("host_call", vec![json!("atom_set_var"), json!(3)]),
        instruction("pop", vec![]),
        instruction("push_const", vec![constant(Constant::Number(0.))]),
        instruction(
            "push_const",
            vec![constant(Constant::String("ready".into()))],
        ),
        instruction("host_call", vec![json!("output"), json!(2)]),
        instruction("return", vec![]),
    ]);
    let mut engine = Engine::new(program);
    let session = engine.world_mut().join("Alice");
    assert_eq!(session.0, 0);
    engine.start().unwrap();
    let fiber = engine.spawn(0, vec![]).unwrap();
    engine.step_tick().unwrap();
    assert_eq!(
        engine.vm().fiber(fiber).unwrap().state,
        FiberState::Complete(Value::Null)
    );
    let deltas = engine.world_mut().drain_deltas().collect::<Vec<_>>();
    assert!(deltas.iter().any(|delta|matches!(delta,WorldDelta::AtomVarChanged{name,value:Constant::Number(42.0),..} if name=="health")));
    assert!(deltas.iter().any(|delta|matches!(delta,WorldDelta::Output{session:Some(id),text,..} if id.0==0&&text=="ready")));
}
