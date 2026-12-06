use base64::Engine;
use rustydream_compiler_opendream::opcodes::{OpenDreamOpcode, OperandKind};
use rustydream_compiler_opendream::{decode_mir_bytecode, translate_mir_slice};
use rustydream_ir::mir::{self, CallArguments, CallTarget, Operation, Terminator, UnaryOperation};

#[test]
fn decodes_lifts_and_verifies_real_arithmetic_bytecode() {
    let module = translate_mir_slice(include_bytes!("fixtures/arithmetic.json")).unwrap();
    let procedure = &module.procedures[0];

    mir::verify(procedure).unwrap();
    assert_eq!(procedure.blocks.len(), 1);
    assert!(matches!(
        procedure.blocks[0].instructions[0].operation,
        Operation::Constant { .. }
    ));
    assert!(matches!(
        procedure.blocks[0].terminator,
        Terminator::Return { .. }
    ));
    assert_eq!(
        procedure.pretty(),
        "proc @fixture_add#0(args=0, locals=0) {\n  bb0(): // byte 0\n    %0 = Constant { value: Number(42.0) }; // bytes 0..5\n    Return { value: ValueId(0) }\n}\n"
    );
}

#[test]
fn unary_opcode_family_lowers_to_portable_mir() {
    use OpenDreamOpcode as O;
    let cases = [
        (O::BooleanNot, UnaryOperation::BooleanNot),
        (O::Negate, UnaryOperation::Negate),
        (O::BitNot, UnaryOperation::BitNot),
        (O::IsNull, UnaryOperation::IsNull),
        (O::Length, UnaryOperation::Length),
        (O::Abs, UnaryOperation::Abs),
        (O::Sqrt, UnaryOperation::Sqrt),
        (O::Sin, UnaryOperation::Sin),
        (O::Cos, UnaryOperation::Cos),
        (O::Tan, UnaryOperation::Tan),
        (O::ArcSin, UnaryOperation::ArcSin),
        (O::ArcCos, UnaryOperation::ArcCos),
        (O::ArcTan, UnaryOperation::ArcTan),
        (O::LogE, UnaryOperation::NaturalLog),
    ];
    for (opcode, expected) in cases {
        let mut bytes = vec![O::PushFloat as u8];
        bytes.extend_from_slice(&4f32.to_le_bytes());
        bytes.extend_from_slice(&[opcode as u8, O::Return as u8]);
        let procedure =
            rustydream_compiler_opendream::mir_lowering::lower_procedure(&bytes, &spec(0))
                .unwrap_or_else(|error| panic!("{opcode:?} failed: {error}"));
        assert!(matches!(
            procedure.blocks[0].instructions[1].operation,
            Operation::Unary { operation, .. } if operation == expected
        ));
        mir::verify(&procedure).unwrap();
    }
}

#[test]
fn implicit_fallthrough_returns_the_dm_dot_register() {
    let mut bytes = vec![OpenDreamOpcode::PushFloat as u8];
    bytes.extend_from_slice(&7f32.to_le_bytes());
    bytes.extend_from_slice(&[
        OpenDreamOpcode::AssignNoPush as u8,
        2, // SelfValue is DM's implicit return (`.`) register.
    ]);
    let procedure =
        rustydream_compiler_opendream::mir_lowering::lower_procedure(&bytes, &spec(0)).unwrap();
    let exit = procedure
        .blocks
        .iter()
        .find(|block| block.bytecode_offset == bytes.len() as u32)
        .expect("canonical fallthrough exit");
    assert!(matches!(
        exit.instructions.as_slice(),
        [rustydream_ir::mir::Instruction {
            operation: Operation::OpenDream { opcode: 0x06, operands, .. },
            ..
        }] if matches!(
            operands.as_slice(),
            [rustydream_ir::mir::OpenDreamOperand::Reference { kind: 2, payload: None }]
        )
    ));
    mir::verify(&procedure).unwrap();
}

#[test]
fn global_calls_preserve_all_argument_sources() {
    let cases = [(0, 0), (1, 2), (2, 4), (3, 1), (4, 0)];
    for (kind, slots) in cases {
        let mut bytes = Vec::new();
        for value in 0..slots {
            bytes.push(OpenDreamOpcode::PushFloat as u8);
            bytes.extend_from_slice(&(value as f32).to_le_bytes());
        }
        bytes.push(OpenDreamOpcode::Call as u8);
        bytes.push(11); // GlobalProc reference
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.push(kind);
        bytes.extend_from_slice(&(slots as u32).to_le_bytes());
        bytes.push(OpenDreamOpcode::Return as u8);
        let procedure =
            rustydream_compiler_opendream::mir_lowering::lower_procedure(&bytes, &spec(0))
                .unwrap_or_else(|error| panic!("argument kind {kind} failed: {error}"));
        let call = procedure.blocks[0]
            .instructions
            .iter()
            .find_map(|instruction| match &instruction.operation {
                Operation::Call { target, arguments } => Some((target, arguments)),
                _ => None,
            })
            .expect("semantic call");
        assert!(matches!(call.0, CallTarget::Global(0)));
        assert!(matches!(
            (kind, call.1),
            (0, CallArguments::None)
                | (1, CallArguments::Positional(_))
                | (2, CallArguments::Keyed(_))
                | (3, CallArguments::ArgList(_))
                | (4, CallArguments::ForwardCurrent)
        ));
        mir::verify(&procedure).unwrap();
    }
}

#[test]
fn external_call_statement_keeps_library_symbol_and_runtime_arguments_separate() {
    // "HEAD"; "rustg_git_revparse"; "rust_g64"; CallStatement(FromStack, 1); Return
    let mut bytes = Vec::new();
    for string in 0..3u32 {
        bytes.push(OpenDreamOpcode::PushString as u8);
        bytes.extend_from_slice(&string.to_le_bytes());
    }
    bytes.push(OpenDreamOpcode::CallStatement as u8);
    bytes.push(1); // FromStack
    bytes.extend_from_slice(&1u32.to_le_bytes());
    bytes.push(OpenDreamOpcode::Return as u8);

    let procedure =
        rustydream_compiler_opendream::mir_lowering::lower_procedure(&bytes, &spec(0)).unwrap();
    let (target, arguments) = procedure.blocks[0]
        .instructions
        .iter()
        .find_map(|instruction| match &instruction.operation {
            Operation::Call {
                target: target @ CallTarget::External { .. },
                arguments,
            } => Some((target, arguments)),
            _ => None,
        })
        .expect("semantic external call");
    let CallTarget::External { library, symbol } = target else {
        panic!("expected external target, got {target:?}");
    };
    assert_ne!(library, symbol);
    let CallArguments::Positional(runtime_arguments) = arguments else {
        panic!("expected positional runtime arguments");
    };
    assert_eq!(runtime_arguments.len(), 1);
    assert_ne!(runtime_arguments[0], *library);
    assert_ne!(runtime_arguments[0], *symbol);
    mir::verify(&procedure).unwrap();
}

#[test]
fn branch_joined_external_call_keeps_its_runtime_argument() {
    // Real OpenDream shape for `call(RUST_G || detect(), "symbol")("HEAD")`:
    // the library expression short-circuits into a block beginning with
    // CallStatement, so the symbol is not in the immediately preceding opcode.
    let mut bytes = base64::engine::general_purpose::STANDARD
        .decode("jAIAAADAnwAA3dEAAAYKvAUAAC8jAAAACgthAAAAAAAAAAAjAQEAAAA=")
        .unwrap();
    bytes.push(OpenDreamOpcode::Return as u8);
    let mut procedure_spec = spec(0);
    procedure_spec.global_count = 1469;
    procedure_spec.procedure_count = 98;
    let procedure =
        rustydream_compiler_opendream::mir_lowering::lower_procedure(&bytes, &procedure_spec)
            .unwrap();
    let (target, arguments) = procedure
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .find_map(|instruction| match &instruction.operation {
            Operation::Call {
                target: target @ CallTarget::StatementPair { .. },
                arguments,
            } => Some((target, arguments)),
            _ => None,
        })
        .expect("semantic two-source call");
    assert!(matches!(target, CallTarget::StatementPair { .. }));
    assert!(matches!(arguments, CallArguments::Positional(values) if values.len() == 1));
    mir::verify(&procedure).unwrap();
}

#[test]
fn branch_joined_external_call_finds_symbol_below_multiple_arguments() {
    // Real bytecode for a two-argument rust-g wrapper. The symbol remains the
    // penultimate stack value; its slot does not move with argument count.
    let bytes = base64::engine::general_purpose::STANDARD
        .decode("BggBTAwRAAAAAzWGAACFCAGHAgAAAAgACAEDNoYAAAYKvAUAAC81AAAACgthAAAAAAAAAAAjAQIAAAAQ")
        .unwrap();
    let procedure_spec = rustydream_compiler_opendream::MirProcedureSpec {
        id: 99,
        name: "rustg_git_commit_date".into(),
        argument_count: 2,
        parameter_names: vec!["rev".into(), "format".into()],
        local_count: 0,
        global_count: 1469,
        procedure_count: 98,
    };
    let procedure =
        rustydream_compiler_opendream::mir_lowering::lower_procedure(&bytes, &procedure_spec)
            .unwrap();
    let arguments = procedure
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .find_map(|instruction| match &instruction.operation {
            Operation::Call {
                target: CallTarget::StatementPair { .. },
                arguments,
            } => Some(arguments),
            _ => None,
        })
        .expect("semantic two-source call");
    assert!(matches!(arguments, CallArguments::Positional(values) if values.len() == 2));
    mir::verify(&procedure).unwrap();
}

#[test]
fn branch_joined_external_call_recovers_a_zero_argument_symbol() {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode("A0yGAAAGCr4FAAAvGwAAAAoLbgAAAAAAAAAAIwAAAAAAEA==")
        .unwrap();
    let procedure_spec = rustydream_compiler_opendream::MirProcedureSpec {
        id: 113,
        name: "verdigris_init".into(),
        argument_count: 0,
        parameter_names: Vec::new(),
        local_count: 0,
        global_count: 1471,
        procedure_count: 114,
    };
    let procedure =
        rustydream_compiler_opendream::mir_lowering::lower_procedure(&bytes, &procedure_spec)
            .unwrap();
    let arguments = procedure
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .find_map(|instruction| match &instruction.operation {
            Operation::Call {
                target: CallTarget::StatementPair { .. },
                arguments,
            } => Some(arguments),
            _ => None,
        })
        .expect("semantic two-source call");
    assert!(matches!(arguments, CallArguments::None));
    mir::verify(&procedure).unwrap();
}

#[test]
fn object_call_statement_keeps_receiver_proc_and_runtime_arguments_separate() {
    let mut bytes = vec![OpenDreamOpcode::PushNRefs as u8];
    bytes.extend_from_slice(&3u32.to_le_bytes());
    for local in 0..3u8 {
        bytes.extend_from_slice(&[9, local]);
    }
    bytes.push(OpenDreamOpcode::CallStatement as u8);
    bytes.push(1); // FromStack
    bytes.extend_from_slice(&1u32.to_le_bytes());
    bytes.push(OpenDreamOpcode::Return as u8);
    let procedure =
        rustydream_compiler_opendream::mir_lowering::lower_procedure(&bytes, &spec(3)).unwrap();
    let (target, arguments) = procedure.blocks[0]
        .instructions
        .iter()
        .find_map(|instruction| match &instruction.operation {
            Operation::Call { target, arguments } => Some((target, arguments)),
            _ => None,
        })
        .expect("semantic object call");
    assert!(matches!(target, CallTarget::StatementPair { .. }));
    assert!(matches!(arguments, CallArguments::Positional(values) if values.len() == 1));
    mir::verify(&procedure).unwrap();
}

#[test]
fn object_call_statement_survives_a_preserved_outer_expression_operand() {
    // `0 | call(receiver, procedure)(arglist)` leaves the bitwise lhs below
    // the three-value call tuple. The tuple must still lower as DynamicOn.
    let mut bytes = vec![OpenDreamOpcode::PushFloat as u8];
    bytes.extend_from_slice(&0.0f32.to_le_bytes());
    for local in 0..3u8 {
        bytes.extend_from_slice(&[
            OpenDreamOpcode::PushReferenceValue as u8,
            9, // local reference
            local,
        ]);
    }
    bytes.push(OpenDreamOpcode::CallStatement as u8);
    bytes.push(3); // ArgList
    bytes.extend_from_slice(&1u32.to_le_bytes());
    bytes.push(OpenDreamOpcode::BitOr as u8);
    bytes.push(OpenDreamOpcode::Return as u8);

    let procedure =
        rustydream_compiler_opendream::mir_lowering::lower_procedure(&bytes, &spec(3)).unwrap();
    let (target, arguments) = procedure.blocks[0]
        .instructions
        .iter()
        .find_map(|instruction| match &instruction.operation {
            Operation::Call { target, arguments } => Some((target, arguments)),
            _ => None,
        })
        .expect("semantic object call");
    assert!(matches!(target, CallTarget::StatementPair { .. }));
    assert!(matches!(arguments, CallArguments::ArgList(_)));
    mir::verify(&procedure).unwrap();
}

#[test]
fn imported_mir_preserves_formal_parameter_names() {
    let mut document: serde_json::Value =
        serde_json::from_slice(include_bytes!("fixtures/arithmetic.json")).unwrap();
    document["Procs"][0]["Arguments"] = serde_json::json!([
        {"Name": "target", "Type": 0},
        {"Name": "amount", "Type": 0}
    ]);
    let module = translate_mir_slice(&serde_json::to_vec(&document).unwrap()).unwrap();
    assert_eq!(
        module.procedures[0]
            .parameters
            .iter()
            .map(|parameter| parameter.name.as_str())
            .collect::<Vec<_>>(),
        ["target", "amount"]
    );
    assert!(module.procedures[0]
        .parameters
        .iter()
        .all(|parameter| parameter.default.is_none()));
}

#[test]
fn global_initializer_is_an_addressable_verified_mir_procedure() {
    // CreateList(0); AssignNoPush Global(0); PushNull; Return.
    let bytecode = [0x22, 0, 0, 0, 0, 0x85, 10, 0, 0, 0, 0, 0x11, 0x10];
    let mut document: serde_json::Value =
        serde_json::from_slice(include_bytes!("fixtures/arithmetic.json")).unwrap();
    document["Globals"] = serde_json::json!({"GlobalCount": 1, "Names": ["boot"], "Globals": {}});
    document["GlobalInitProc"] = serde_json::json!({
        "Name": "<init>",
        "MaxStackSize": 1,
        "Bytecode": base64::engine::general_purpose::STANDARD.encode(bytecode)
    });

    let module = translate_mir_slice(&serde_json::to_vec(&document).unwrap()).unwrap();
    let init = module
        .global_init_procedure()
        .expect("global init entrypoint");
    assert_eq!(init.id, 1);
    assert!(matches!(
        init.blocks[0].instructions[0].operation,
        Operation::CreateList { ref values } if values.is_empty()
    ));
    assert!(matches!(
        init.blocks[0].instructions[1].operation,
        Operation::Store {
            place: mir::Place::Global(0),
            ..
        }
    ));
    mir::verify_module(&module).unwrap();
}

#[test]
fn boot_format_string_lowers_to_semantic_mir() {
    // PushString(0); FormatString(1); Return.
    let bytecode = [0x03, 0, 0, 0, 0, 0x04, 0, 0, 0, 0, 1, 0, 0, 0, 0x10];
    let procedure = rustydream_compiler_opendream::mir_lowering::lower_procedure(
        &bytecode,
        &rustydream_compiler_opendream::MirProcedureSpec {
            id: 0,
            name: "<global_init>".into(),
            argument_count: 0,
            parameter_names: Vec::new(),
            local_count: 0,
            global_count: 0,
            procedure_count: 0,
        },
    )
    .unwrap();
    assert!(matches!(
        procedure.blocks[0].instructions[1].operation,
        Operation::FormatString { ref values, .. } if values.len() == 1
    ));
    mir::verify(&procedure).unwrap();
}

#[test]
fn reconstructs_stack_values_across_real_control_flow() {
    let module = translate_mir_slice(include_bytes!("fixtures/bytecode_subset.json")).unwrap();
    let flow = &module.procedures[1];

    mir::verify(flow).unwrap();
    assert_eq!(flow.blocks.len(), 3);
    assert!(matches!(
        flow.blocks[0].terminator,
        Terminator::Branch { .. }
    ));
    assert!(flow.blocks.iter().any(|block| {
        block
            .instructions
            .iter()
            .any(|instruction| matches!(instruction.operation, Operation::Call { .. }))
    }));
}

#[test]
fn rejects_stack_height_disagreement_when_the_join_reads_the_missing_value() {
    // null; if-false merge; null; jump merge; merge: return
    let bytes = [0x11, 0x0c, 12, 0, 0, 0, 0x11, 0x0e, 12, 0, 0, 0, 0x10];
    let spec = rustydream_compiler_opendream::MirProcedureSpec {
        id: 0,
        name: "bad_merge".into(),
        argument_count: 0,
        parameter_names: Vec::new(),
        local_count: 0,
        global_count: 0,
        procedure_count: 1,
    };
    let error =
        rustydream_compiler_opendream::mir_lowering::lower_procedure(&bytes, &spec).unwrap_err();
    assert!(matches!(
        error,
        rustydream_compiler_opendream::MirLoweringError::StackUnderflow { .. }
    ));
}

#[test]
fn decoder_retains_byte_offsets() {
    let decoded = decode_mir_bytecode(&[0x38, 0, 0, 0x28, 0x42, 0x10]).unwrap();
    assert_eq!(decoded[0].offset, 0);
    assert_eq!(decoded[0].end_offset, 5);
    assert_eq!(decoded[1].offset, 5);
}

#[test]
fn stack_values_cross_edges_as_block_arguments() {
    // 7; null; if-false join; jump join; join: return
    let bytes = [
        0x38, 0, 0, 0xe0, 0x40, 0x11, 0x0c, 16, 0, 0, 0, 0x0e, 16, 0, 0, 0, 0x10,
    ];
    let spec = rustydream_compiler_opendream::MirProcedureSpec {
        id: 0,
        name: "edge_value".into(),
        argument_count: 0,
        parameter_names: Vec::new(),
        local_count: 0,
        global_count: 0,
        procedure_count: 1,
    };
    let procedure =
        rustydream_compiler_opendream::mir_lowering::lower_procedure(&bytes, &spec).unwrap();
    assert_eq!(procedure.blocks[2].parameters.len(), 1);
    assert!(matches!(
        procedure.blocks[2].terminator,
        Terminator::Return { value }
            if value == procedure.blocks[2].parameters[0].value
    ));
}

#[test]
fn pinned_opcode_manifest_is_complete_and_round_trips() {
    assert_eq!(OpenDreamOpcode::ALL.len(), 150);
    let mut bytes = std::collections::BTreeSet::new();
    for opcode in OpenDreamOpcode::ALL {
        let byte = *opcode as u8;
        assert!(bytes.insert(byte), "duplicate opcode byte {byte:#04x}");
        assert_eq!(OpenDreamOpcode::from_byte(byte), Some(*opcode));
    }
}

#[test]
fn decoder_accepts_every_pinned_opcode_and_its_operand_layout() {
    for &opcode in OpenDreamOpcode::ALL {
        let mut bytes = vec![opcode as u8];
        for kind in opcode.metadata().operands {
            match kind {
                OperandKind::ArgType => bytes.push(0),
                OperandKind::Reference => bytes.push(0), // NoRef
                _ => bytes.extend_from_slice(&0u32.to_le_bytes()),
            }
        }
        // Every variable-width instruction starts with a zero count here, so
        // its repeated operand sequence is empty.
        let decoded = decode_mir_bytecode(&bytes)
            .unwrap_or_else(|error| panic!("failed to decode {opcode:?}: {error}"));
        assert_eq!(decoded.len(), 1, "{opcode:?}");
        assert_eq!(decoded[0].end_offset as usize, bytes.len(), "{opcode:?}");
    }
}

fn spec(locals: u16) -> rustydream_compiler_opendream::MirProcedureSpec {
    rustydream_compiler_opendream::MirProcedureSpec {
        id: 0,
        name: "cfg".into(),
        argument_count: 0,
        parameter_names: Vec::new(),
        local_count: locals,
        global_count: 1,
        procedure_count: 1,
    }
}

#[test]
fn short_circuit_cfg_uses_edge_specific_stack_arguments() {
    // null; and join; null (RHS); join: return
    let bytes = [0x11, 0x15, 7, 0, 0, 0, 0x11, 0x10];
    let procedure =
        rustydream_compiler_opendream::mir_lowering::lower_procedure(&bytes, &spec(0)).unwrap();
    match &procedure.blocks[0].terminator {
        Terminator::OpenDreamBranch {
            fallthrough_arguments,
            target_arguments,
            ..
        } => {
            assert_eq!(fallthrough_arguments.len(), 0);
            assert_eq!(target_arguments.len(), 1);
        }
        other => panic!("unexpected terminator {other:?}"),
    }
    mir::verify(&procedure).unwrap();
}

#[test]
fn spawn_has_distinct_child_and_parent_cfg_edges() {
    // delay; spawn parent; child returns 1; parent implicit-null return
    let bytes = [0x11, 0x4d, 11, 0, 0, 0, 0x98, 0, 0, 0x80, 0x3f];
    let procedure =
        rustydream_compiler_opendream::mir_lowering::lower_procedure(&bytes, &spec(0)).unwrap();
    assert!(matches!(
        procedure.blocks[0].terminator,
        Terminator::Spawn { .. }
    ));
    mir::verify(&procedure).unwrap();
}

#[test]
fn try_blocks_create_verified_exception_edges_with_preserved_stack() {
    // preserved null; try handler -> local0; throw null; endtry; return; handler: return
    let bytes = [
        0x11, 0x6f, 15, 0, 0, 0, 9, 0, 0x11, 0x5a, 0x71, 0x10, 0x11, 0x10, 0x10,
    ];
    let procedure =
        rustydream_compiler_opendream::mir_lowering::lower_procedure(&bytes, &spec(1)).unwrap();
    let protected = procedure
        .blocks
        .iter()
        .find(|block| block.bytecode_offset == 8)
        .unwrap();
    let edge = protected.exception.as_ref().expect("exception edge");
    assert_eq!(edge.arguments.len(), 1);
    assert_eq!(edge.exception_local, Some(0));
    mir::verify(&procedure).unwrap();
}

#[test]
fn switch_match_and_miss_edges_have_the_runtime_stack_shapes() {
    let bytes = [0x11, 0x11, 0x32, 12, 0, 0, 0, 0x0e, 13, 0, 0, 0, 0x11, 0x10];
    let procedure =
        rustydream_compiler_opendream::mir_lowering::lower_procedure(&bytes, &spec(0)).unwrap();
    match &procedure.blocks[0].terminator {
        Terminator::OpenDreamBranch {
            fallthrough_arguments,
            target_arguments,
            ..
        } => {
            assert_eq!(fallthrough_arguments.len(), 1);
            assert_eq!(target_arguments.len(), 0);
        }
        other => panic!("unexpected terminator {other:?}"),
    }
    mir::verify(&procedure).unwrap();
}

#[test]
fn enumeration_success_and_exhaustion_are_both_cfg_edges() {
    let bytes = [
        0x3b, 0, 0, 0, 0, 9, 0, 17, 0, 0, 0, 0x11, 0x0e, 18, 0, 0, 0, 0x11, 0x10,
    ];
    let procedure =
        rustydream_compiler_opendream::mir_lowering::lower_procedure(&bytes, &spec(1)).unwrap();
    assert!(matches!(
        procedure.blocks[0].terminator,
        Terminator::OpenDreamBranch { .. }
    ));
    mir::verify(&procedure).unwrap();
}

#[test]
fn every_non_control_opcode_normalizes_into_verified_mir() {
    use OpenDreamOpcode as O;
    for &opcode in OpenDreamOpcode::ALL {
        if matches!(
            opcode,
            O::Jump
                | O::JumpIfFalse
                | O::BooleanAnd
                | O::BooleanOr
                | O::SwitchCase
                | O::SwitchCaseRange
                | O::Spawn
                | O::JumpIfNull
                | O::JumpIfNullNoPop
                | O::JumpIfTrueReference
                | O::JumpIfFalseReference
                | O::JumpIfReferenceFalse
                | O::SwitchOnFloat
                | O::SwitchOnString
                | O::Enumerate
                | O::EnumerateAssoc
                | O::EnumerateNoAssign
                | O::Try
                | O::TryNoValue
                | O::Return
                | O::ReturnReferenceValue
                | O::ReturnFloat
                | O::Throw
                | O::Error
        ) {
            continue;
        }

        let mut bytes = vec![0x11; 16];
        bytes.push(opcode as u8);
        for kind in opcode.metadata().operands {
            match kind {
                OperandKind::ArgType => bytes.push(0),
                OperandKind::Reference => bytes.extend_from_slice(&[9, 0]),
                _ => bytes.extend_from_slice(&0u32.to_le_bytes()),
            }
        }
        bytes.push(0x10);
        let procedure =
            rustydream_compiler_opendream::mir_lowering::lower_procedure(&bytes, &spec(1))
                .unwrap_or_else(|error| panic!("failed to lower {opcode:?}: {error}"));
        mir::verify(&procedure)
            .unwrap_or_else(|error| panic!("failed to verify {opcode:?}: {error}"));
    }
}

#[test]
fn every_edge_sensitive_opcode_reconstructs_and_verifies() {
    use OpenDreamOpcode as O;
    let cases = [
        (O::BooleanAnd, 4, 5),
        (O::BooleanOr, 4, 5),
        (O::SwitchCase, 4, 3),
        (O::SwitchCaseRange, 3, 2),
        (O::JumpIfNull, 5, 4),
        (O::JumpIfNullNoPop, 5, 5),
        (O::JumpIfTrueReference, 5, 6),
        (O::JumpIfFalseReference, 5, 6),
        (O::JumpIfReferenceFalse, 5, 5),
        (O::SwitchOnFloat, 5, 4),
        (O::SwitchOnString, 5, 4),
        (O::Enumerate, 5, 5),
        (O::EnumerateAssoc, 5, 5),
        (O::EnumerateNoAssign, 5, 5),
    ];
    for (opcode, fall_height, target_height) in cases {
        let mut bytes = vec![0x11; 5];
        bytes.push(opcode as u8);
        let mut label_slot = None;
        for kind in opcode.metadata().operands {
            match kind {
                OperandKind::ArgType => bytes.push(0),
                OperandKind::Reference => bytes.extend_from_slice(&[9, 0]),
                OperandKind::Label => {
                    label_slot = Some(bytes.len());
                    bytes.extend_from_slice(&0u32.to_le_bytes());
                }
                _ => bytes.extend_from_slice(&0u32.to_le_bytes()),
            }
        }
        let common = fall_height.max(target_height);
        bytes.extend(std::iter::repeat_n(0x11, common - fall_height));
        bytes.push(0x0e);
        let join_slot = bytes.len();
        bytes.extend_from_slice(&0u32.to_le_bytes());
        let target = bytes.len() as u32;
        bytes.extend(std::iter::repeat_n(0x11, common - target_height));
        let join = bytes.len() as u32;
        bytes.push(0x10);
        bytes[label_slot.unwrap()..label_slot.unwrap() + 4].copy_from_slice(&target.to_le_bytes());
        bytes[join_slot..join_slot + 4].copy_from_slice(&join.to_le_bytes());

        let procedure =
            rustydream_compiler_opendream::mir_lowering::lower_procedure(&bytes, &spec(1))
                .unwrap_or_else(|error| panic!("failed to reconstruct {opcode:?}: {error}"));
        assert!(matches!(
            procedure.blocks[0].terminator,
            Terminator::OpenDreamBranch { .. }
        ));
        mir::verify(&procedure).unwrap();
    }
}

#[test]
fn try_without_binding_and_compact_return_terminators_lower() {
    let try_bytes = [0x70, 10, 0, 0, 0, 0x11, 0x5a, 0x71, 0x11, 0x10, 0x11, 0x10];
    let procedure =
        rustydream_compiler_opendream::mir_lowering::lower_procedure(&try_bytes, &spec(0)).unwrap();
    let protected = procedure
        .blocks
        .iter()
        .find(|block| block.bytecode_offset == 5)
        .unwrap();
    assert_eq!(protected.exception.as_ref().unwrap().exception_local, None);
    mir::verify(&procedure).unwrap();

    let compact_returns: &[&[u8]] = &[
        &[0x97, 9, 0],
        &[0x98, 0, 0, 0x80, 0x3f],
        &[0x11, 0x5a],
        &[0x35],
    ];
    for bytes in compact_returns {
        let procedure =
            rustydream_compiler_opendream::mir_lowering::lower_procedure(bytes, &spec(1)).unwrap();
        mir::verify(&procedure).unwrap();
    }
}

#[test]
fn complex_reference_kinds_contribute_to_stack_reconstruction() {
    // owner; PushReferenceValue Field(string 0); return
    let field_load = [0x11, 0x06, 12, 0, 0, 0, 0, 0x10];
    let procedure =
        rustydream_compiler_opendream::mir_lowering::lower_procedure(&field_load, &spec(0))
            .unwrap();
    assert!(procedure.blocks[0]
        .instructions
        .iter()
        .any(|instruction| matches!(
            instruction.operation,
            Operation::OpenDream { opcode: 0x06, .. }
        )));
    mir::verify(&procedure).unwrap();

    // collection; index; value; Assign ListIndex; return
    let index_assign = [0x11, 0x11, 0x11, 0x09, 7, 0x10];
    let procedure =
        rustydream_compiler_opendream::mir_lowering::lower_procedure(&index_assign, &spec(0))
            .unwrap();
    mir::verify(&procedure).unwrap();

    let underflow =
        rustydream_compiler_opendream::mir_lowering::lower_procedure(&[0x06, 7, 0x10], &spec(0));
    assert!(matches!(
        underflow,
        Err(rustydream_compiler_opendream::MirLoweringError::StackUnderflow { needed: 2, .. })
    ));
}

#[test]
fn all_encoded_reference_kinds_reach_verified_mir() {
    for kind in 0u8..=16 {
        let mut bytes = vec![];
        if matches!(kind, 6 | 11 | 14) {
            // Proc-only references are read through Call.
            bytes.push(0x0a);
            bytes.push(kind);
            if matches!(kind, 11 | 14) {
                bytes.extend_from_slice(&0u32.to_le_bytes());
            }
            bytes.push(0);
            bytes.extend_from_slice(&0u32.to_le_bytes());
        } else {
            bytes.extend(std::iter::repeat_n(
                0x11,
                if kind == 7 {
                    2
                } else if kind == 12 {
                    1
                } else {
                    0
                },
            ));
            bytes.push(0x06); // PushReferenceValue
            bytes.push(kind);
            match kind {
                8 | 9 => bytes.push(0),
                10..=13 => bytes.extend_from_slice(&0u32.to_le_bytes()),
                _ => {}
            }
        }
        bytes.push(0x10);
        let rich_spec = rustydream_compiler_opendream::MirProcedureSpec {
            id: 0,
            name: "references".into(),
            argument_count: 1,
            parameter_names: vec!["value".into()],
            local_count: 1,
            global_count: 1,
            procedure_count: 1,
        };
        let procedure =
            rustydream_compiler_opendream::mir_lowering::lower_procedure(&bytes, &rich_spec)
                .unwrap_or_else(|error| panic!("reference kind {kind} failed: {error}"));
        mir::verify(&procedure).unwrap();
    }
}

#[test]
fn nonzero_compact_opcodes_have_exact_expanded_stack_arity() {
    use OpenDreamOpcode as O;
    let compact = [
        O::PushNRefs,
        O::PushNFloats,
        O::PushNResources,
        O::PushNStrings,
        O::PushNOfStringFloats,
        O::NPushFloatAssign,
        O::CreateListNFloats,
        O::CreateListNStrings,
        O::CreateListNRefs,
        O::CreateListNResources,
    ];
    for opcode in compact {
        let mut bytes = vec![opcode as u8];
        bytes.extend_from_slice(&2u32.to_le_bytes());
        for _ in 0..2 {
            match opcode {
                O::PushNRefs | O::CreateListNRefs => bytes.extend_from_slice(&[9, 0]),
                O::PushNFloats | O::CreateListNFloats => {
                    bytes.extend_from_slice(&1f32.to_le_bytes())
                }
                O::PushNResources
                | O::PushNStrings
                | O::CreateListNStrings
                | O::CreateListNResources => bytes.extend_from_slice(&0u32.to_le_bytes()),
                O::PushNOfStringFloats => {
                    bytes.extend_from_slice(&0u32.to_le_bytes());
                    bytes.extend_from_slice(&1f32.to_le_bytes());
                }
                O::NPushFloatAssign => {
                    bytes.extend_from_slice(&1f32.to_le_bytes());
                    bytes.extend_from_slice(&[9, 0]);
                }
                _ => unreachable!(),
            }
        }
        if opcode == O::NPushFloatAssign {
            bytes.push(0x11);
        }
        bytes.push(0x10);
        let procedure =
            rustydream_compiler_opendream::mir_lowering::lower_procedure(&bytes, &spec(1))
                .unwrap_or_else(|error| panic!("compact {opcode:?} failed: {error}"));
        mir::verify(&procedure).unwrap();
    }
}
