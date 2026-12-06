use rustydream_compiler_opendream::{lower_bytecode, translate_slice};
use rustydream_ir::{Constant, Instruction, Procedure, Program};
use rustydream_vm::{FiberState, Value, Vm};

/// This fixture follows the pinned OpenDream JSON schema and contains actual
/// OpenDream bytecode for `return 40 + 2`. It tests the whole compiler boundary,
/// not a hand-authored RustyDream instruction stream.
#[test]
fn executes_a_translated_opendream_json_procedure() {
    let json = include_bytes!("../../compiler-opendream/tests/fixtures/arithmetic.json");
    let program = translate_slice(json).expect("fixture should translate");
    let procedure = &program.procedures[0];
    assert!(procedure.lowering_error.is_none());
    assert_eq!(
        procedure
            .instructions
            .iter()
            .map(|instruction| instruction.opcode.as_str())
            .collect::<Vec<_>>(),
        ["push_const", "return"]
    );

    let procedure_id = procedure.id;
    let mut vm = Vm::new(program);
    let fiber = vm.spawn(procedure_id, vec![]).unwrap();
    vm.step_tick();
    assert_eq!(
        vm.fiber(fiber).unwrap().state,
        FiberState::Complete(Value::Number(42.0))
    );
}

#[test]
fn executes_bridge_lowered_extended_call_contract() {
    let mut call = lower_bytecode(&[0x0a, 11, 1, 0, 0, 0, 2, 4, 0, 0, 0], &[], &[]).unwrap();
    let push = |value: Constant| Instruction {
        opcode: "push_const".into(),
        operands: vec![serde_json::to_value(value).unwrap()],
    };
    let mut instructions = vec![
        push(Constant::Null),
        push(Constant::Number(10.)),
        push(Constant::String("b".into())),
        push(Constant::Number(5.)),
    ];
    instructions.append(&mut call);
    instructions.push(Instruction {
        opcode: "return".into(),
        operands: vec![],
    });
    let caller = Procedure {
        id: 0,
        name: "caller".into(),
        instructions,
        ..Procedure::default()
    };
    let callee = Procedure {
        id: 1,
        name: "sum".into(),
        parameters: vec!["a".into(), "b".into()],
        instructions: vec![
            Instruction {
                opcode: "load_arg".into(),
                operands: vec![serde_json::json!(0)],
            },
            Instruction {
                opcode: "load_arg".into(),
                operands: vec![serde_json::json!(1)],
            },
            Instruction {
                opcode: "add".into(),
                operands: vec![],
            },
            Instruction {
                opcode: "return".into(),
                operands: vec![],
            },
        ],
        ..Procedure::default()
    };
    let mut vm = Vm::new(Program {
        procedures: vec![caller, callee],
        ..Program::default()
    });
    let fiber = vm.spawn(0, vec![]).unwrap();
    vm.step_tick();
    assert_eq!(
        vm.fiber(fiber).unwrap().state,
        FiberState::Complete(Value::Number(15.))
    );
}

#[test]
fn executes_bridge_lowered_short_circuit_control_flow() {
    let instructions = lower_bytecode(&[0x11, 0x15, 7, 0, 0, 0, 0x10], &[], &[]).unwrap();
    assert_eq!(instructions[1].opcode, "boolean_and");
    let procedure = Procedure {
        id: 0,
        name: "short_circuit".into(),
        instructions,
        ..Procedure::default()
    };
    let mut vm = Vm::new(Program {
        procedures: vec![procedure],
        ..Program::default()
    });
    let fiber = vm.spawn(0, vec![]).unwrap();
    vm.step_tick();
    assert_eq!(
        vm.fiber(fiber).unwrap().state,
        FiberState::Complete(Value::Null)
    );
}

#[test]
fn executes_real_opendream_control_flow_calls_and_globals() {
    let json = include_bytes!("../../compiler-opendream/tests/fixtures/bytecode_subset.json");
    let program = translate_slice(json).expect("actual compiler output should translate");
    assert!(program
        .procedures
        .iter()
        .all(|p| p.lowering_error.is_none()));
    let mut vm = Vm::new(program);
    let fiber = vm.spawn(1, vec![Value::Number(2.0)]).unwrap();
    vm.step_tick();
    assert_eq!(
        vm.fiber(fiber).unwrap().state,
        FiberState::Complete(Value::Number(5.0))
    );
    assert_eq!(vm.global("g"), Some(&Value::Number(4.0)));
}
