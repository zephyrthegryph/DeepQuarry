//! Typed decoding and stack-to-MIR lifting for the pinned OpenDream bytecode.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

use crate::opcodes::{OpenDreamOpcode, OperandKind};
use rustydream_ir::mir::{
    self, BasicBlock, BinaryOperation, BlockId, BlockParameter, BytecodeSpan, CallTarget,
    ConstantValue, ExceptionEdge, Instruction, OpenDreamOperand, Operation, Place, Terminator,
    UnaryOperation, ValueId, ValueType,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reference {
    Null,
    Src,
    SelfValue,
    Usr,
    Args,
    World,
    SuperProc,
    ListIndex,
    Argument(u8),
    Local(u8),
    Global(u32),
    GlobalProc(u32),
    Field(u32),
    SrcField(u32),
    SrcProc(u32),
    Callee,
    Caller,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DecodedOperand {
    Byte(u8),
    Integer { kind: OperandKind, value: u32 },
    Float(f32),
    Reference(Reference),
}

#[derive(Clone, Debug, PartialEq)]
pub enum DecodedOpcode {
    PushNull,
    PushFloat(f32),
    PushString(u32),
    PushType(u32),
    Load(Reference),
    Assign(Reference),
    Binary(BinaryOperation),
    Pop,
    CallGlobal {
        procedure: u32,
        argument_kind: u8,
        argument_count: u32,
    },
    Jump(u32),
    JumpIfFalse(u32),
    Return,
    /// A fully decoded pinned OpenDream instruction not yet normalized into a
    /// dedicated semantic variant. Operands never contain undecoded bytes.
    OpenDream {
        opcode: OpenDreamOpcode,
        operands: Vec<DecodedOperand>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct DecodedInstruction {
    pub offset: u32,
    pub end_offset: u32,
    pub opcode: DecodedOpcode,
}

#[derive(Clone, Debug)]
pub struct ProcedureSpec {
    pub id: u32,
    pub name: String,
    pub argument_count: u16,
    pub parameter_names: Vec<String>,
    pub local_count: u16,
    pub global_count: u32,
    pub procedure_count: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MirLoweringError {
    Document(String),
    Decode {
        offset: u32,
        opcode: Option<u8>,
        message: String,
    },
    InvalidTarget {
        offset: u32,
        target: u32,
    },
    StackUnderflow {
        offset: u32,
        needed: usize,
        available: usize,
    },
    StackMerge {
        block_offset: u32,
        expected: usize,
        actual: usize,
    },
    UnsupportedReference {
        offset: u32,
        kind: u8,
    },
    InvalidArgument {
        offset: u32,
        argument: u8,
    },
    InvalidLocal {
        offset: u32,
        local: u8,
    },
    InvalidGlobal {
        offset: u32,
        global: u32,
    },
    InvalidProcedure {
        offset: u32,
        procedure: u32,
    },
    Verification(mir::VerifyError),
}

impl fmt::Display for MirLoweringError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for MirLoweringError {}

struct Reader<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl Reader<'_> {
    fn byte(&mut self, start: u32, opcode: Option<u8>) -> Result<u8, MirLoweringError> {
        let value =
            self.bytes
                .get(self.offset)
                .copied()
                .ok_or_else(|| MirLoweringError::Decode {
                    offset: start,
                    opcode,
                    message: "truncated byte operand".into(),
                })?;
        self.offset += 1;
        Ok(value)
    }

    fn u32(&mut self, start: u32, opcode: u8) -> Result<u32, MirLoweringError> {
        let end = self
            .offset
            .checked_add(4)
            .ok_or_else(|| MirLoweringError::Decode {
                offset: start,
                opcode: Some(opcode),
                message: "operand overflow".into(),
            })?;
        let bytes = self
            .bytes
            .get(self.offset..end)
            .ok_or_else(|| MirLoweringError::Decode {
                offset: start,
                opcode: Some(opcode),
                message: "truncated 32-bit operand".into(),
            })?;
        self.offset = end;
        Ok(u32::from_le_bytes(
            bytes.try_into().expect("four-byte slice"),
        ))
    }
}

fn decode_reference(
    reader: &mut Reader<'_>,
    start: u32,
    opcode: u8,
) -> Result<Reference, MirLoweringError> {
    let kind = reader.byte(start, Some(opcode))?;
    match kind {
        0 => Ok(Reference::Null),
        1 => Ok(Reference::Src),
        2 => Ok(Reference::SelfValue),
        3 => Ok(Reference::Usr),
        4 => Ok(Reference::Args),
        5 => Ok(Reference::World),
        6 => Ok(Reference::SuperProc),
        7 => Ok(Reference::ListIndex),
        8 => Ok(Reference::Argument(reader.byte(start, Some(opcode))?)),
        9 => Ok(Reference::Local(reader.byte(start, Some(opcode))?)),
        10 => Ok(Reference::Global(reader.u32(start, opcode)?)),
        11 => Ok(Reference::GlobalProc(reader.u32(start, opcode)?)),
        12 => Ok(Reference::Field(reader.u32(start, opcode)?)),
        13 => Ok(Reference::SrcField(reader.u32(start, opcode)?)),
        14 => Ok(Reference::SrcProc(reader.u32(start, opcode)?)),
        15 => Ok(Reference::Callee),
        16 => Ok(Reference::Caller),
        _ => Err(MirLoweringError::UnsupportedReference {
            offset: start,
            kind,
        }),
    }
}

fn decode_operand(
    reader: &mut Reader<'_>,
    start: u32,
    opcode: u8,
    kind: OperandKind,
) -> Result<DecodedOperand, MirLoweringError> {
    Ok(match kind {
        OperandKind::ArgType => DecodedOperand::Byte(reader.byte(start, Some(opcode))?),
        OperandKind::Float => DecodedOperand::Float(f32::from_bits(reader.u32(start, opcode)?)),
        OperandKind::Reference => {
            DecodedOperand::Reference(decode_reference(reader, start, opcode)?)
        }
        OperandKind::StackDelta
        | OperandKind::Resource
        | OperandKind::TypeId
        | OperandKind::ProcId
        | OperandKind::EnumeratorId
        | OperandKind::FilterId
        | OperandKind::ListSize
        | OperandKind::Int
        | OperandKind::Label
        | OperandKind::String
        | OperandKind::FormatCount
        | OperandKind::PickCount
        | OperandKind::ConcatCount => DecodedOperand::Integer {
            kind,
            value: reader.u32(start, opcode)?,
        },
    })
}

fn decode_generic(
    reader: &mut Reader<'_>,
    start: u32,
    byte: u8,
    opcode: OpenDreamOpcode,
) -> Result<DecodedOpcode, MirLoweringError> {
    let metadata = opcode.metadata();
    let mut operands = Vec::new();
    for &kind in metadata.operands {
        operands.push(decode_operand(reader, start, byte, kind)?);
    }
    if metadata.variable_args {
        let count = match operands.first() {
            Some(DecodedOperand::Integer { value, .. }) => *value as usize,
            _ => unreachable!("variable opcode begins with an integer count"),
        };
        let repeated: &[OperandKind] = match opcode {
            OpenDreamOpcode::PushNRefs | OpenDreamOpcode::CreateListNRefs => {
                &[OperandKind::Reference]
            }
            OpenDreamOpcode::PushNFloats | OpenDreamOpcode::CreateListNFloats => {
                &[OperandKind::Float]
            }
            OpenDreamOpcode::PushNResources | OpenDreamOpcode::CreateListNResources => {
                &[OperandKind::Resource]
            }
            OpenDreamOpcode::PushNStrings | OpenDreamOpcode::CreateListNStrings => {
                &[OperandKind::String]
            }
            OpenDreamOpcode::PushNOfStringFloats => &[OperandKind::String, OperandKind::Float],
            OpenDreamOpcode::NPushFloatAssign => &[OperandKind::Float, OperandKind::Reference],
            _ => {
                return Err(MirLoweringError::Decode {
                    offset: start,
                    opcode: Some(byte),
                    message: "unknown variable operand grammar".into(),
                });
            }
        };
        for _ in 0..count {
            for &kind in repeated {
                operands.push(decode_operand(reader, start, byte, kind)?);
            }
        }
    }
    Ok(DecodedOpcode::OpenDream { opcode, operands })
}

/// Decode the semantic core used by the pinned, no-optimization OpenDream
/// fixtures. Unsupported operations fail before CFG construction; extending
/// this enum does not require changing the MIR verifier.
pub fn decode(bytes: &[u8]) -> Result<Vec<DecodedInstruction>, MirLoweringError> {
    let mut reader = Reader { bytes, offset: 0 };
    let mut decoded = Vec::new();
    while reader.offset < bytes.len() {
        let start = reader.offset as u32;
        let opcode = reader.byte(start, None)?;
        let operation = match opcode {
            0x02 => DecodedOpcode::PushType(reader.u32(start, opcode)?),
            0x03 => DecodedOpcode::PushString(reader.u32(start, opcode)?),
            0x06 => {
                let reference = decode_reference(&mut reader, start, opcode)?;
                if matches!(
                    reference,
                    Reference::Null
                        | Reference::Argument(_)
                        | Reference::Local(_)
                        | Reference::Global(_)
                ) {
                    DecodedOpcode::Load(reference)
                } else {
                    DecodedOpcode::OpenDream {
                        opcode: OpenDreamOpcode::PushReferenceValue,
                        operands: vec![DecodedOperand::Reference(reference)],
                    }
                }
            }
            0x08 => DecodedOpcode::Binary(BinaryOperation::Add),
            0x09 => {
                let reference = decode_reference(&mut reader, start, opcode)?;
                if matches!(
                    reference,
                    Reference::Argument(_) | Reference::Local(_) | Reference::Global(_)
                ) {
                    DecodedOpcode::Assign(reference)
                } else {
                    DecodedOpcode::OpenDream {
                        opcode: OpenDreamOpcode::Assign,
                        operands: vec![DecodedOperand::Reference(reference)],
                    }
                }
            }
            0x0c => DecodedOpcode::JumpIfFalse(reader.u32(start, opcode)?),
            0x0e => DecodedOpcode::Jump(reader.u32(start, opcode)?),
            0x0f => DecodedOpcode::Binary(BinaryOperation::Equal),
            0x10 => DecodedOpcode::Return,
            0x11 => DecodedOpcode::PushNull,
            0x12 => DecodedOpcode::Binary(BinaryOperation::Subtract),
            0x13 => DecodedOpcode::Binary(BinaryOperation::Less),
            0x14 => DecodedOpcode::Binary(BinaryOperation::Greater),
            0x19 => DecodedOpcode::Binary(BinaryOperation::Modulus),
            0x1d => DecodedOpcode::Binary(BinaryOperation::LessEqual),
            0x25 => DecodedOpcode::Binary(BinaryOperation::NotEqual),
            0x27 => DecodedOpcode::Binary(BinaryOperation::Divide),
            0x28 => DecodedOpcode::Binary(BinaryOperation::Multiply),
            0x31 => DecodedOpcode::Binary(BinaryOperation::GreaterEqual),
            0x38 => DecodedOpcode::PushFloat(f32::from_bits(reader.u32(start, opcode)?)),
            0x51 => DecodedOpcode::Pop,
            0x0a => {
                let reference = decode_reference(&mut reader, start, opcode)?;
                let argument_kind = reader.byte(start, Some(opcode))?;
                let argument_count = reader.u32(start, opcode)?;
                if let Reference::GlobalProc(procedure) = reference {
                    DecodedOpcode::CallGlobal {
                        procedure,
                        argument_kind,
                        argument_count,
                    }
                } else {
                    DecodedOpcode::OpenDream {
                        opcode: OpenDreamOpcode::Call,
                        operands: vec![
                            DecodedOperand::Reference(reference),
                            DecodedOperand::Byte(argument_kind),
                            DecodedOperand::Integer {
                                kind: OperandKind::StackDelta,
                                value: argument_count,
                            },
                        ],
                    }
                }
            }
            _ => match OpenDreamOpcode::from_byte(opcode) {
                Some(known) => decode_generic(&mut reader, start, opcode, known)?,
                None => {
                    return Err(MirLoweringError::Decode {
                        offset: start,
                        opcode: Some(opcode),
                        message: "unknown opcode".into(),
                    });
                }
            },
        };
        decoded.push(DecodedInstruction {
            offset: start,
            end_offset: reader.offset as u32,
            opcode: operation,
        });
    }
    Ok(decoded)
}

fn stack_effect(instruction: &DecodedInstruction) -> (usize, usize) {
    match &instruction.opcode {
        DecodedOpcode::PushNull
        | DecodedOpcode::PushFloat(_)
        | DecodedOpcode::PushString(_)
        | DecodedOpcode::PushType(_)
        | DecodedOpcode::Load(_) => (0, 1),
        DecodedOpcode::Assign(_) => (1, 1),
        DecodedOpcode::Binary(_) => (2, 1),
        DecodedOpcode::Pop | DecodedOpcode::JumpIfFalse(_) | DecodedOpcode::Return => (1, 0),
        DecodedOpcode::CallGlobal { argument_count, .. } => (*argument_count as usize, 1),
        DecodedOpcode::Jump(_) => (0, 0),
        DecodedOpcode::OpenDream { opcode, operands } => generic_stack_effect(*opcode, operands),
    }
}

/// Returns the stack effect using the bytecode context that OpenDream omits from
/// `CallStatement` itself. That opcode accepts either `(arguments, proc)` or
/// `(arguments, proc_id, object)`. The compiler emits the complete call tuple
/// with `PushNRefs`, so its arity disambiguates the two forms.
fn contextual_stack_effect(
    previous: Option<&DecodedInstruction>,
    instruction: &DecodedInstruction,
    available: usize,
) -> (usize, usize) {
    let DecodedOpcode::OpenDream {
        opcode: OpenDreamOpcode::CallStatement,
        operands,
    } = &instruction.opcode
    else {
        return stack_effect(instruction);
    };
    let arguments = operands
        .iter()
        .find_map(|operand| match operand {
            DecodedOperand::Integer {
                kind: OperandKind::StackDelta,
                value,
            } => Some(*value as usize),
            _ => None,
        })
        .expect("CallStatement stack delta");
    // CallStatement's bytecode does not encode whether `call()` has one
    // callable operand or an object/procedure pair. A surrounding expression
    // can leave an unrelated value below the complete call tuple (for example
    // `NONE | call(object, proc)(arglist)`), so equality with the tuple size
    // incorrectly discards the object/procedure form. The topmost complete
    // tuple is the call expression; preserved expression operands remain below
    // it and are not part of `inputs`.
    let argument_kind = operands
        .iter()
        .find_map(|operand| match operand {
            DecodedOperand::Byte(value) => Some(*value),
            _ => None,
        })
        .expect("CallStatement argument kind");
    // OpenDream deliberately records the one-source stack effect even though
    // the runtime may pop a second callable operand after inspecting the
    // source's value type. Keep that declared effect for ordinary positional
    // calls so branch-joined external calls can be recovered by the string
    // provenance pass below. ArgList calls need no positional stack slots, so
    // an additional complete receiver/procedure pair can be recognized even
    // when an enclosing expression has left a value beneath it.
    let has_pair = call_statement_pair_kind(previous, arguments).is_some()
        || (argument_kind == 3 && available >= arguments + 2);
    if has_pair {
        (arguments + 2, 1)
    } else {
        (arguments + 1, 1)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CallStatementPairKind {
    Object,
    External,
}

fn call_statement_pair_kind(
    previous: Option<&DecodedInstruction>,
    arguments: usize,
) -> Option<CallStatementPairKind> {
    let previous = previous?;
    match &previous.opcode {
        DecodedOpcode::PushString(_) => Some(CallStatementPairKind::External),
        DecodedOpcode::OpenDream {
            opcode: OpenDreamOpcode::PushNRefs | OpenDreamOpcode::PushNStrings,
            operands,
        } => operands
            .iter()
            .find_map(|operand| match operand {
                DecodedOperand::Integer { value, .. } => Some(*value as usize),
                _ => None,
            })
            .filter(|count| *count == arguments + 2)
            .map(|_| {
                if matches!(
                    &previous.opcode,
                    DecodedOpcode::OpenDream {
                        opcode: OpenDreamOpcode::PushNStrings,
                        ..
                    }
                ) {
                    CallStatementPairKind::External
                } else {
                    CallStatementPairKind::Object
                }
            }),
        _ => None,
    }
}

fn generic_stack_effect(opcode: OpenDreamOpcode, operands: &[DecodedOperand]) -> (usize, usize) {
    let metadata = opcode.metadata();
    let delta = metadata
        .operands
        .iter()
        .zip(operands)
        .find_map(|(kind, operand)| {
            (*kind == OperandKind::StackDelta).then(|| match operand {
                DecodedOperand::Integer { value, .. } => *value as i32,
                _ => unreachable!(),
            })
        })
        .unwrap_or(metadata.stack_delta);
    let count = metadata
        .operands
        .iter()
        .zip(operands)
        .find_map(|(kind, operand)| {
            matches!(
                kind,
                OperandKind::Int
                    | OperandKind::ListSize
                    | OperandKind::FormatCount
                    | OperandKind::PickCount
                    | OperandKind::ConcatCount
            )
            .then(|| match operand {
                DecodedOperand::Integer { value, .. } => *value as usize,
                _ => unreachable!(),
            })
        })
        .unwrap_or(0);
    let reference_cost = decoded_reference_cost(operands);
    let reference_cost = if matches!(
        opcode,
        OpenDreamOpcode::JumpIfTrueReference
            | OpenDreamOpcode::JumpIfFalseReference
            | OpenDreamOpcode::Try
            | OpenDreamOpcode::TryNoValue
    ) {
        0
    } else {
        reference_cost
    };
    let argument_stack_size = metadata
        .operands
        .iter()
        .zip(operands)
        .find_map(|(kind, operand)| {
            (*kind == OperandKind::StackDelta).then(|| match operand {
                DecodedOperand::Integer { value, .. } => *value as usize,
                _ => unreachable!(),
            })
        });
    if let Some(arguments) = argument_stack_size {
        return match opcode {
            OpenDreamOpcode::Rgb | OpenDreamOpcode::Gradient | OpenDreamOpcode::Animate => {
                (arguments, 1)
            }
            OpenDreamOpcode::Call => (arguments + reference_cost, 1),
            OpenDreamOpcode::DereferenceCall | OpenDreamOpcode::CallStatement => (arguments + 1, 1),
            // The runtime pops the constructor override value before the type.
            // OpenDream's compiler-side stack accounting does not include it.
            OpenDreamOpcode::CreateObject => (arguments + 2, 1),
            _ => unreachable!("all StackDelta operand opcodes are classified"),
        };
    }
    match opcode {
        OpenDreamOpcode::Prompt => return (5, 1),
        OpenDreamOpcode::PushNRefs => return (reference_cost, count),
        OpenDreamOpcode::PushNFloats
        | OpenDreamOpcode::PushNResources
        | OpenDreamOpcode::PushNStrings => return (0, count),
        OpenDreamOpcode::PushNOfStringFloats => return (0, count * 2),
        OpenDreamOpcode::NPushFloatAssign | OpenDreamOpcode::PushFloatAssign => {
            return (reference_cost, 0);
        }
        OpenDreamOpcode::CreateListNFloats
        | OpenDreamOpcode::CreateListNStrings
        | OpenDreamOpcode::CreateListNResources => return (0, 1),
        OpenDreamOpcode::CreateListNRefs => return (reference_cost, 1),
        OpenDreamOpcode::PushStringFloat => return (0, 2),
        OpenDreamOpcode::CreateList | OpenDreamOpcode::CreateMultidimensionalList => {
            return (count, 1);
        }
        OpenDreamOpcode::CreateAssociativeList
        | OpenDreamOpcode::CreateStrictAssociativeList
        | OpenDreamOpcode::PickWeighted => return (count * 2, 1),
        OpenDreamOpcode::PickUnweighted
        | OpenDreamOpcode::MassConcatenation
        | OpenDreamOpcode::FormatString => return (count, 1),
        _ => {}
    }
    let produced = match opcode {
        OpenDreamOpcode::Return
        | OpenDreamOpcode::ReturnReferenceValue
        | OpenDreamOpcode::ReturnFloat
        | OpenDreamOpcode::Throw
        | OpenDreamOpcode::Error
        | OpenDreamOpcode::Pop
        | OpenDreamOpcode::PopReference
        | OpenDreamOpcode::Input
        | OpenDreamOpcode::AssignNoPush
        | OpenDreamOpcode::AppendNoPush
        | OpenDreamOpcode::NullRef
        | OpenDreamOpcode::DeleteObject
        | OpenDreamOpcode::Browse
        | OpenDreamOpcode::BrowseResource
        | OpenDreamOpcode::OutputControl
        | OpenDreamOpcode::Output
        | OpenDreamOpcode::OutputReference
        | OpenDreamOpcode::Ftp
        | OpenDreamOpcode::Link
        | OpenDreamOpcode::CreateListEnumerator
        | OpenDreamOpcode::CreateRangeEnumerator
        | OpenDreamOpcode::CreateTypeEnumerator
        | OpenDreamOpcode::CreateFilteredListEnumerator
        | OpenDreamOpcode::DestroyEnumerator
        | OpenDreamOpcode::Enumerate
        | OpenDreamOpcode::EnumerateAssoc
        | OpenDreamOpcode::EnumerateNoAssign
        | OpenDreamOpcode::Try
        | OpenDreamOpcode::TryNoValue
        | OpenDreamOpcode::EndTry
        | OpenDreamOpcode::DebuggerBreakpoint
        | OpenDreamOpcode::Jump
        | OpenDreamOpcode::JumpIfFalse
        | OpenDreamOpcode::Spawn
        | OpenDreamOpcode::BooleanAnd
        | OpenDreamOpcode::BooleanOr
        | OpenDreamOpcode::SwitchCase
        | OpenDreamOpcode::SwitchCaseRange
        | OpenDreamOpcode::JumpIfNull
        | OpenDreamOpcode::JumpIfNullNoPop
        | OpenDreamOpcode::JumpIfTrueReference
        | OpenDreamOpcode::JumpIfFalseReference
        | OpenDreamOpcode::JumpIfReferenceFalse
        | OpenDreamOpcode::SwitchOnFloat
        | OpenDreamOpcode::SwitchOnString => 0,
        _ => 1,
    };
    let consumed = (produced as i32 - delta).max(0) as usize;
    (consumed + reference_cost, produced)
}

fn decoded_reference_cost(operands: &[DecodedOperand]) -> usize {
    operands
        .iter()
        .map(|operand| match operand {
            DecodedOperand::Reference(Reference::Field(_)) => 1,
            DecodedOperand::Reference(Reference::ListIndex) => 2,
            _ => 0,
        })
        .sum()
}

fn mir_operand(operand: &DecodedOperand) -> OpenDreamOperand {
    match operand {
        DecodedOperand::Byte(value) => OpenDreamOperand::ArgumentType(*value),
        DecodedOperand::Integer { kind, value } => match kind {
            OperandKind::StackDelta => OpenDreamOperand::StackDelta(*value as i32),
            OperandKind::Resource => OpenDreamOperand::Resource(*value),
            OperandKind::TypeId => OpenDreamOperand::Type(*value),
            OperandKind::ProcId => OpenDreamOperand::Procedure(*value),
            OperandKind::EnumeratorId => OpenDreamOperand::Enumerator(*value),
            OperandKind::FilterId => OpenDreamOperand::Filter(*value),
            OperandKind::ListSize => OpenDreamOperand::ListSize(*value),
            OperandKind::Int => OpenDreamOperand::Integer(*value),
            OperandKind::Label => OpenDreamOperand::Label(*value),
            OperandKind::String => OpenDreamOperand::String(*value),
            OperandKind::FormatCount => OpenDreamOperand::FormatCount(*value),
            OperandKind::PickCount => OpenDreamOperand::PickCount(*value),
            OperandKind::ConcatCount => OpenDreamOperand::ConcatCount(*value),
            OperandKind::ArgType | OperandKind::Float | OperandKind::Reference => unreachable!(),
        },
        DecodedOperand::Float(value) => OpenDreamOperand::Float(*value),
        DecodedOperand::Reference(reference) => {
            let (kind, payload) = match reference {
                Reference::Null => (0, None),
                Reference::Src => (1, None),
                Reference::SelfValue => (2, None),
                Reference::Usr => (3, None),
                Reference::Args => (4, None),
                Reference::World => (5, None),
                Reference::SuperProc => (6, None),
                Reference::ListIndex => (7, None),
                Reference::Argument(v) => (8, Some(*v as u32)),
                Reference::Local(v) => (9, Some(*v as u32)),
                Reference::Global(v) => (10, Some(*v)),
                Reference::GlobalProc(v) => (11, Some(*v)),
                Reference::Field(v) => (12, Some(*v)),
                Reference::SrcField(v) => (13, Some(*v)),
                Reference::SrcProc(v) => (14, Some(*v)),
                Reference::Callee => (15, None),
                Reference::Caller => (16, None),
            };
            OpenDreamOperand::Reference { kind, payload }
        }
    }
}

fn block_successors(block: &[DecodedInstruction], byte_len: u32) -> Vec<u32> {
    let Some(last) = block.last() else {
        return vec![];
    };
    match &last.opcode {
        DecodedOpcode::Jump(target) => vec![*target],
        DecodedOpcode::JumpIfFalse(target) => vec![last.end_offset, *target],
        DecodedOpcode::Return => vec![],
        DecodedOpcode::OpenDream { opcode, operands } => {
            let target = operands.iter().rev().find_map(|operand| match operand {
                DecodedOperand::Integer {
                    kind: OperandKind::Label,
                    value,
                } => Some(*value),
                _ => None,
            });
            match (opcode, target) {
                (
                    OpenDreamOpcode::BooleanAnd
                    | OpenDreamOpcode::BooleanOr
                    | OpenDreamOpcode::SwitchCase
                    | OpenDreamOpcode::SwitchCaseRange
                    | OpenDreamOpcode::JumpIfNull
                    | OpenDreamOpcode::JumpIfNullNoPop
                    | OpenDreamOpcode::JumpIfTrueReference
                    | OpenDreamOpcode::JumpIfFalseReference
                    | OpenDreamOpcode::JumpIfReferenceFalse
                    | OpenDreamOpcode::SwitchOnFloat
                    | OpenDreamOpcode::SwitchOnString
                    | OpenDreamOpcode::Enumerate
                    | OpenDreamOpcode::EnumerateAssoc
                    | OpenDreamOpcode::EnumerateNoAssign,
                    Some(target),
                ) => vec![last.end_offset, target],
                (OpenDreamOpcode::Spawn, Some(target)) => vec![last.end_offset, target],
                (
                    OpenDreamOpcode::Throw
                    | OpenDreamOpcode::Error
                    | OpenDreamOpcode::ReturnFloat
                    | OpenDreamOpcode::ReturnReferenceValue,
                    _,
                ) => vec![],
                _ if last.end_offset <= byte_len => vec![last.end_offset],
                _ => vec![],
            }
        }
        _ if last.end_offset <= byte_len => vec![last.end_offset],
        _ => vec![],
    }
}

fn outgoing_heights(
    block: &[DecodedInstruction],
    input: usize,
    byte_len: u32,
) -> Result<Vec<(u32, usize)>, MirLoweringError> {
    let Some(last) = block.last() else {
        return Ok(vec![]);
    };
    let mut height = input;
    for (index, instruction) in block[..block.len() - 1].iter().enumerate() {
        let (consumed, produced) = contextual_stack_effect(
            index.checked_sub(1).map(|previous| &block[previous]),
            instruction,
            height,
        );
        if height < consumed {
            return Err(MirLoweringError::StackUnderflow {
                offset: instruction.offset,
                needed: consumed,
                available: height,
            });
        }
        height = height - consumed + produced;
    }
    let target = match &last.opcode {
        DecodedOpcode::OpenDream { operands, .. } => {
            operands.iter().rev().find_map(|operand| match operand {
                DecodedOperand::Integer {
                    kind: OperandKind::Label,
                    value,
                } => Some(*value),
                _ => None,
            })
        }
        _ => None,
    };
    let need = |count: usize| {
        if height < count {
            Err(MirLoweringError::StackUnderflow {
                offset: last.offset,
                needed: count,
                available: height,
            })
        } else {
            Ok(())
        }
    };
    Ok(match (&last.opcode, target) {
        (
            DecodedOpcode::OpenDream {
                opcode: OpenDreamOpcode::BooleanAnd | OpenDreamOpcode::BooleanOr,
                ..
            },
            Some(target),
        ) => {
            need(1)?;
            vec![(last.end_offset, height - 1), (target, height)]
        }
        (
            DecodedOpcode::OpenDream {
                opcode: OpenDreamOpcode::SwitchCase,
                ..
            },
            Some(target),
        ) => {
            need(2)?;
            vec![(last.end_offset, height - 1), (target, height - 2)]
        }
        (
            DecodedOpcode::OpenDream {
                opcode: OpenDreamOpcode::SwitchCaseRange,
                ..
            },
            Some(target),
        ) => {
            need(3)?;
            vec![(last.end_offset, height - 2), (target, height - 3)]
        }
        (
            DecodedOpcode::OpenDream {
                opcode: OpenDreamOpcode::SwitchOnFloat | OpenDreamOpcode::SwitchOnString,
                ..
            },
            Some(target),
        ) => {
            need(1)?;
            vec![(last.end_offset, height), (target, height - 1)]
        }
        (
            DecodedOpcode::OpenDream {
                opcode: OpenDreamOpcode::JumpIfNull,
                ..
            },
            Some(target),
        ) => {
            need(1)?;
            vec![(last.end_offset, height), (target, height - 1)]
        }
        (
            DecodedOpcode::OpenDream {
                opcode: OpenDreamOpcode::JumpIfNullNoPop,
                ..
            },
            Some(target),
        ) => {
            need(1)?;
            vec![(last.end_offset, height), (target, height)]
        }
        (
            DecodedOpcode::OpenDream {
                opcode: OpenDreamOpcode::JumpIfTrueReference | OpenDreamOpcode::JumpIfFalseReference,
                operands,
            },
            Some(target),
        ) => {
            let cost = decoded_reference_cost(operands);
            need(cost)?;
            vec![(last.end_offset, height), (target, height - cost + 1)]
        }
        (
            DecodedOpcode::OpenDream {
                opcode: OpenDreamOpcode::JumpIfReferenceFalse,
                operands,
            },
            Some(target),
        ) => {
            let cost = decoded_reference_cost(operands);
            need(cost)?;
            vec![(last.end_offset, height - cost), (target, height - cost)]
        }
        (
            DecodedOpcode::OpenDream {
                opcode: OpenDreamOpcode::Enumerate | OpenDreamOpcode::EnumerateAssoc,
                operands,
            },
            Some(target),
        ) => {
            let cost = decoded_reference_cost(operands);
            need(cost)?;
            vec![(last.end_offset, height - cost), (target, height)]
        }
        (
            DecodedOpcode::OpenDream {
                opcode: OpenDreamOpcode::EnumerateNoAssign,
                ..
            },
            Some(target),
        ) => vec![(last.end_offset, height), (target, height)],
        (
            DecodedOpcode::OpenDream {
                opcode: OpenDreamOpcode::Spawn,
                ..
            },
            Some(target),
        ) => {
            need(1)?;
            vec![(last.end_offset, height - 1), (target, height - 1)]
        }
        _ => {
            let (consumed, produced) = contextual_stack_effect(
                block.len().checked_sub(2).map(|previous| &block[previous]),
                last,
                height,
            );
            need(consumed)?;
            let output = height - consumed + produced;
            block_successors(block, byte_len)
                .into_iter()
                .map(|successor| (successor, output))
                .collect()
        }
    })
}

fn definitely_string_inputs(
    blocks: &BTreeMap<u32, Vec<DecodedInstruction>>,
    heights: &BTreeMap<u32, usize>,
    byte_len: u32,
) -> Result<BTreeMap<u32, Vec<bool>>, MirLoweringError> {
    let mut inputs = BTreeMap::from([(0, Vec::new())]);
    let mut queue = VecDeque::from([0]);
    while let Some(offset) = queue.pop_front() {
        let block = &blocks[&offset];
        let mut stack = inputs[&offset].clone();
        for (index, instruction) in block.iter().enumerate().take(block.len().saturating_sub(1)) {
            let (consumed, produced) = contextual_stack_effect(
                index.checked_sub(1).map(|previous| &block[previous]),
                instruction,
                stack.len(),
            );
            if stack.len() < consumed {
                break;
            }
            stack.truncate(stack.len() - consumed);
            let pushed_strings = match &instruction.opcode {
                DecodedOpcode::PushString(_) => produced,
                DecodedOpcode::OpenDream {
                    opcode: OpenDreamOpcode::PushNStrings,
                    ..
                } => produced,
                _ => 0,
            };
            stack.extend((0..produced).map(|slot| slot < pushed_strings));
        }
        let successors = block_successors(block, byte_len);
        for successor in successors {
            let height = heights.get(&successor).copied().unwrap_or(0);
            let mut edge_stack = stack.clone();
            let preserves_short_circuit_value = block.last().is_some_and(|last| {
                matches!(
                    &last.opcode,
                    DecodedOpcode::OpenDream {
                        opcode: OpenDreamOpcode::BooleanAnd | OpenDreamOpcode::BooleanOr,
                        operands,
                    } if operands.iter().any(|operand| matches!(operand,
                        DecodedOperand::Integer { kind: OperandKind::Label, value } if *value == successor))
                )
            });
            if !preserves_short_circuit_value {
                if let Some(last) = block.last() {
                    let (consumed, produced) = contextual_stack_effect(
                        block.len().checked_sub(2).map(|previous| &block[previous]),
                        last,
                        edge_stack.len(),
                    );
                    if edge_stack.len() >= consumed {
                        edge_stack.truncate(edge_stack.len() - consumed);
                        let pushed_strings =
                            usize::from(matches!(last.opcode, DecodedOpcode::PushString(_)));
                        edge_stack.extend((0..produced).map(|slot| slot < pushed_strings));
                    } else {
                        edge_stack.clear();
                    }
                }
            }
            let outgoing = if edge_stack.len() >= height {
                edge_stack[edge_stack.len() - height..].to_vec()
            } else {
                vec![false; height]
            };
            let changed = match inputs.get_mut(&successor) {
                None => {
                    inputs.insert(successor, outgoing);
                    true
                }
                Some(existing) => {
                    let common = existing.len().min(outgoing.len());
                    let merged = existing[existing.len() - common..]
                        .iter()
                        .zip(&outgoing[outgoing.len() - common..])
                        .map(|(left, right)| *left && *right)
                        .collect::<Vec<_>>();
                    if *existing == merged {
                        false
                    } else {
                        *existing = merged;
                        true
                    }
                }
            };
            if changed {
                queue.push_back(successor);
            }
        }
    }
    Ok(inputs)
}

fn pop(
    stack: &mut Vec<ValueId>,
    count: usize,
    offset: u32,
) -> Result<Vec<ValueId>, MirLoweringError> {
    if stack.len() < count {
        return Err(MirLoweringError::StackUnderflow {
            offset,
            needed: count,
            available: stack.len(),
        });
    }
    Ok(stack.split_off(stack.len() - count))
}

fn edge_arguments(stack: &[ValueId], expected: usize) -> Vec<ValueId> {
    stack[stack.len().saturating_sub(expected)..].to_vec()
}

fn place(
    reference: &Reference,
    spec: &ProcedureSpec,
    offset: u32,
) -> Result<Place, MirLoweringError> {
    match *reference {
        Reference::Argument(index) if (index as u16) < spec.argument_count => {
            Ok(Place::Argument(index))
        }
        Reference::Argument(index) => Err(MirLoweringError::InvalidArgument {
            offset,
            argument: index,
        }),
        Reference::Local(index) if (index as u16) < spec.local_count => Ok(Place::Local(index)),
        Reference::Local(index) => Err(MirLoweringError::InvalidLocal {
            offset,
            local: index,
        }),
        Reference::Global(index) if index < spec.global_count => Ok(Place::Global(index)),
        Reference::Global(index) => Err(MirLoweringError::InvalidGlobal {
            offset,
            global: index,
        }),
        Reference::Null => Err(MirLoweringError::UnsupportedReference { offset, kind: 0 }),
        Reference::Src
        | Reference::SelfValue
        | Reference::Usr
        | Reference::Args
        | Reference::World
        | Reference::SuperProc
        | Reference::ListIndex
        | Reference::GlobalProc(_)
        | Reference::Field(_)
        | Reference::SrcField(_)
        | Reference::SrcProc(_)
        | Reference::Callee
        | Reference::Caller => Err(MirLoweringError::UnsupportedReference { offset, kind: 0xff }),
    }
}

fn validate_decoded_reference(
    reference: &Reference,
    spec: &ProcedureSpec,
    offset: u32,
) -> Result<(), MirLoweringError> {
    match reference {
        Reference::Argument(index) if *index as u16 >= spec.argument_count => {
            Err(MirLoweringError::InvalidArgument {
                offset,
                argument: *index,
            })
        }
        Reference::Local(index) if *index as u16 >= spec.local_count => {
            Err(MirLoweringError::InvalidLocal {
                offset,
                local: *index,
            })
        }
        Reference::Global(index) if *index >= spec.global_count => {
            Err(MirLoweringError::InvalidGlobal {
                offset,
                global: *index,
            })
        }
        Reference::GlobalProc(index) if *index >= spec.procedure_count => {
            Err(MirLoweringError::InvalidProcedure {
                offset,
                procedure: *index,
            })
        }
        _ => Ok(()),
    }
}

pub fn lower_procedure(
    bytes: &[u8],
    spec: &ProcedureSpec,
) -> Result<mir::Procedure, MirLoweringError> {
    if bytes.is_empty() {
        let procedure = empty_procedure(spec);
        mir::verify(&procedure).map_err(MirLoweringError::Verification)?;
        return Ok(procedure);
    }
    let decoded = decode(bytes)?;
    let instruction_offsets: BTreeSet<_> = decoded
        .iter()
        .map(|instruction| instruction.offset)
        .collect();
    // Keep a canonical empty exit block. OpenDream emits jumps directly to the
    // bytecode-end offset, and ordinary fallthrough must join that same exit.
    let mut leaders = BTreeSet::from([0, bytes.len() as u32]);
    for instruction in &decoded {
        match instruction.opcode {
            DecodedOpcode::Jump(target) | DecodedOpcode::JumpIfFalse(target) => {
                if target != bytes.len() as u32 && !instruction_offsets.contains(&target) {
                    return Err(MirLoweringError::InvalidTarget {
                        offset: instruction.offset,
                        target,
                    });
                }
                leaders.insert(target);
                if instruction.end_offset < bytes.len() as u32 {
                    leaders.insert(instruction.end_offset);
                }
            }
            DecodedOpcode::Return if instruction.end_offset < bytes.len() as u32 => {
                leaders.insert(instruction.end_offset);
            }
            DecodedOpcode::OpenDream {
                ref opcode,
                ref operands,
            } => {
                let is_targeted = matches!(
                    opcode,
                    OpenDreamOpcode::BooleanAnd
                        | OpenDreamOpcode::BooleanOr
                        | OpenDreamOpcode::SwitchCase
                        | OpenDreamOpcode::SwitchCaseRange
                        | OpenDreamOpcode::Spawn
                        | OpenDreamOpcode::JumpIfNull
                        | OpenDreamOpcode::JumpIfNullNoPop
                        | OpenDreamOpcode::JumpIfTrueReference
                        | OpenDreamOpcode::JumpIfFalseReference
                        | OpenDreamOpcode::Try
                        | OpenDreamOpcode::TryNoValue
                        | OpenDreamOpcode::Enumerate
                        | OpenDreamOpcode::EnumerateAssoc
                        | OpenDreamOpcode::EnumerateNoAssign
                        | OpenDreamOpcode::JumpIfReferenceFalse
                        | OpenDreamOpcode::SwitchOnFloat
                        | OpenDreamOpcode::SwitchOnString
                );
                if is_targeted {
                    if *opcode == OpenDreamOpcode::Try
                        && !operands.iter().any(|operand| {
                            matches!(operand, DecodedOperand::Reference(Reference::Local(_)))
                        })
                    {
                        return Err(MirLoweringError::Decode {
                            offset: instruction.offset,
                            opcode: Some(*opcode as u8),
                            message: "Try exception destination must be a local reference".into(),
                        });
                    }
                    let target = operands
                        .iter()
                        .rev()
                        .find_map(|operand| match operand {
                            DecodedOperand::Integer {
                                kind: OperandKind::Label,
                                value,
                            } => Some(*value),
                            _ => None,
                        })
                        .expect("target-bearing opcode has an integer operand");
                    if target != bytes.len() as u32 && !instruction_offsets.contains(&target) {
                        return Err(MirLoweringError::InvalidTarget {
                            offset: instruction.offset,
                            target,
                        });
                    }
                    leaders.insert(target);
                    if instruction.end_offset < bytes.len() as u32 {
                        leaders.insert(instruction.end_offset);
                    }
                }
                if *opcode == OpenDreamOpcode::EndTry && instruction.end_offset < bytes.len() as u32
                {
                    leaders.insert(instruction.end_offset);
                }
                if matches!(
                    opcode,
                    OpenDreamOpcode::Throw
                        | OpenDreamOpcode::Error
                        | OpenDreamOpcode::ReturnFloat
                        | OpenDreamOpcode::ReturnReferenceValue
                ) && instruction.end_offset < bytes.len() as u32
                {
                    leaders.insert(instruction.end_offset);
                }
            }
            _ => {}
        }
    }

    let leader_offsets: Vec<_> = leaders.into_iter().collect();
    let mut decoded_blocks = BTreeMap::new();
    for (index, start) in leader_offsets.iter().enumerate() {
        let end = leader_offsets
            .get(index + 1)
            .copied()
            .unwrap_or(bytes.len() as u32);
        decoded_blocks.insert(
            *start,
            decoded
                .iter()
                .filter(|item| item.offset >= *start && item.offset < end)
                .cloned()
                .collect::<Vec<_>>(),
        );
    }

    let mut heights = BTreeMap::from([(0, 0usize)]);
    let mut queue = VecDeque::from([0]);
    while let Some(offset) = queue.pop_front() {
        let block = &decoded_blocks[&offset];
        let mut successors = outgoing_heights(block, heights[&offset], bytes.len() as u32)?;
        let mut instruction_height = heights[&offset];
        for (index, instruction) in block.iter().enumerate() {
            if let DecodedOpcode::OpenDream {
                opcode: OpenDreamOpcode::Try | OpenDreamOpcode::TryNoValue,
                operands,
            } = &instruction.opcode
            {
                let target = operands
                    .iter()
                    .find_map(|operand| match operand {
                        DecodedOperand::Integer {
                            kind: OperandKind::Label,
                            value,
                        } => Some(*value),
                        _ => None,
                    })
                    .expect("try target");
                successors.push((target, instruction_height));
            }
            let (consumed, produced) = contextual_stack_effect(
                index.checked_sub(1).map(|previous| &block[previous]),
                instruction,
                instruction_height,
            );
            if instruction_height >= consumed {
                instruction_height = instruction_height - consumed + produced;
            }
        }
        for (successor, height) in successors {
            match heights.get(&successor) {
                Some(expected) if *expected != height => {
                    // OpenDream permits dead operand-stack temporaries to reach
                    // a join with different depths. Keep only the common top
                    // suffix; lowering below will still reject the block if it
                    // actually reads more incoming values than this.
                    let common = (*expected).min(height);
                    if common != *expected {
                        heights.insert(successor, common);
                        queue.push_back(successor);
                    }
                }
                Some(_) => {}
                None => {
                    heights.insert(successor, height);
                    queue.push_back(successor);
                }
            }
        }
    }

    let mut handler_at = BTreeMap::new();
    let mut lexical_handlers: Vec<(u32, usize, Option<u8>)> = Vec::new();
    for offset in &leader_offsets {
        handler_at.insert(*offset, lexical_handlers.last().cloned());
        let mut height = heights.get(offset).copied().unwrap_or(0);
        for (index, instruction) in decoded_blocks[offset].iter().enumerate() {
            if let DecodedOpcode::OpenDream { opcode, operands } = &instruction.opcode {
                match opcode {
                    OpenDreamOpcode::Try | OpenDreamOpcode::TryNoValue => {
                        let target = operands
                            .iter()
                            .find_map(|operand| match operand {
                                DecodedOperand::Integer {
                                    kind: OperandKind::Label,
                                    value,
                                } => Some(*value),
                                _ => None,
                            })
                            .expect("try target");
                        let local = operands.iter().find_map(|operand| match operand {
                            DecodedOperand::Reference(Reference::Local(value)) => Some(*value),
                            _ => None,
                        });
                        lexical_handlers.push((target, height, local));
                    }
                    OpenDreamOpcode::EndTry => {
                        lexical_handlers.pop();
                    }
                    _ => {}
                }
            }
            let (consumed, produced) = contextual_stack_effect(
                index
                    .checked_sub(1)
                    .map(|previous| &decoded_blocks[offset][previous]),
                instruction,
                height,
            );
            if height >= consumed {
                height = height - consumed + produced;
            }
        }
    }

    let string_inputs = definitely_string_inputs(&decoded_blocks, &heights, bytes.len() as u32)?;
    let joined_call_blocks = decoded_blocks
        .iter()
        .filter_map(|(offset, block)| {
            let DecodedOpcode::OpenDream {
                opcode: OpenDreamOpcode::CallStatement,
                operands,
            } = &block.first()?.opcode
            else {
                return None;
            };
            let arguments = operands.iter().find_map(|operand| match operand {
                DecodedOperand::Integer {
                    kind: OperandKind::StackDelta,
                    value,
                } => Some(*value as usize),
                _ => None,
            })?;
            let strings = string_inputs.get(offset)?;
            // Emit order is `arguments..., procedure, source`; the callable
            // procedure is therefore always immediately below the source,
            // independent of the number of runtime arguments or any preserved
            // expression values beneath the complete tuple.
            let procedure_slot = strings.len().checked_sub(2)?;
            (strings.len() >= arguments + 2 && strings[procedure_slot]).then_some(*offset)
        })
        .collect::<BTreeSet<_>>();

    // Recompute successor depths now that branch-joined callable pairs are
    // known. Their extra source value is real stack input, not a dead prefix.
    let mut corrected_heights = BTreeMap::from([(0, 0usize)]);
    let mut corrected_queue = VecDeque::from([0]);
    while let Some(offset) = corrected_queue.pop_front() {
        if joined_call_blocks.is_empty() {
            break;
        }
        let input = corrected_heights[&offset];
        let joined = usize::from(joined_call_blocks.contains(&offset));
        let block = &decoded_blocks[&offset];
        let mut successors = outgoing_heights(block, input, bytes.len() as u32)?;
        let mut instruction_height = input;
        for (index, instruction) in block.iter().enumerate() {
            if let DecodedOpcode::OpenDream {
                opcode: OpenDreamOpcode::Try | OpenDreamOpcode::TryNoValue,
                operands,
            } = &instruction.opcode
            {
                let target = operands
                    .iter()
                    .find_map(|operand| match operand {
                        DecodedOperand::Integer {
                            kind: OperandKind::Label,
                            value,
                        } => Some(*value),
                        _ => None,
                    })
                    .expect("try target");
                successors.push((target, instruction_height));
            }
            let (consumed, produced) = contextual_stack_effect(
                index.checked_sub(1).map(|previous| &block[previous]),
                instruction,
                instruction_height,
            );
            if instruction_height >= consumed {
                instruction_height = instruction_height - consumed + produced;
            }
        }
        for (successor, stale_height) in successors {
            let height = stale_height.saturating_sub(joined);
            match corrected_heights.get(&successor) {
                Some(expected) if *expected != height => {
                    let common = (*expected).min(height);
                    if common != *expected {
                        corrected_heights.insert(successor, common);
                        corrected_queue.push_back(successor);
                    }
                }
                Some(_) => {}
                None => {
                    corrected_heights.insert(successor, height);
                    corrected_queue.push_back(successor);
                }
            }
        }
    }
    if !joined_call_blocks.is_empty() {
        heights = corrected_heights;
    }
    let reachable_offsets: Vec<_> = leader_offsets
        .into_iter()
        .filter(|offset| heights.contains_key(offset))
        .collect();
    let block_ids: BTreeMap<_, _> = reachable_offsets
        .iter()
        .enumerate()
        .map(|(index, offset)| (*offset, BlockId(index as u32)))
        .collect();
    let mut next_value = 0u32;
    let mut parameters = BTreeMap::new();
    for offset in &reachable_offsets {
        let values = (0..heights[offset])
            .map(|_| {
                let value = ValueId(next_value);
                next_value += 1;
                BlockParameter {
                    value,
                    ty: ValueType::Dynamic,
                }
            })
            .collect::<Vec<_>>();
        parameters.insert(*offset, values);
    }

    let mut blocks = Vec::new();
    for offset in &reachable_offsets {
        let decoded_block = &decoded_blocks[offset];
        let block_parameters = parameters[offset].clone();
        let mut stack = block_parameters
            .iter()
            .map(|parameter| parameter.value)
            .collect::<Vec<_>>();
        let mut instructions = Vec::new();
        let mut explicit_terminator = None;
        if *offset == bytes.len() as u32 {
            let value = ValueId(next_value);
            next_value += 1;
            instructions.push(Instruction {
                result: Some(value),
                result_type: Some(ValueType::Dynamic),
                operation: Operation::OpenDream {
                    opcode: OpenDreamOpcode::PushReferenceValue as u8,
                    operands: vec![OpenDreamOperand::Reference {
                        kind: 2,
                        payload: None,
                    }],
                    inputs: Vec::new(),
                    output_count: 1,
                },
                span: BytecodeSpan {
                    start: *offset,
                    end: *offset,
                },
            });
            let exception =
                handler_at[offset]
                    .as_ref()
                    .map(|(target, depth, local)| ExceptionEdge {
                        target: block_ids[target],
                        arguments: block_parameters
                            .iter()
                            .take(*depth)
                            .map(|p| p.value)
                            .collect(),
                        exception_local: *local,
                    });
            blocks.push(BasicBlock {
                id: block_ids[offset],
                bytecode_offset: *offset,
                parameters: block_parameters,
                instructions,
                terminator: Terminator::Return { value },
                exception,
            });
            continue;
        }
        for (instruction_index, decoded_instruction) in decoded_block.iter().enumerate() {
            let span = BytecodeSpan {
                start: decoded_instruction.offset,
                end: decoded_instruction.end_offset,
            };
            let mut emit_result =
                |operation: Operation, ty: ValueType, instructions: &mut Vec<Instruction>| {
                    let result = ValueId(next_value);
                    next_value += 1;
                    instructions.push(Instruction {
                        result: Some(result),
                        result_type: Some(ty),
                        operation,
                        span,
                    });
                    result
                };
            match &decoded_instruction.opcode {
                DecodedOpcode::PushNull => {
                    let result = emit_result(
                        Operation::Constant {
                            value: ConstantValue::Null,
                        },
                        ValueType::Null,
                        &mut instructions,
                    );
                    stack.push(result);
                }
                DecodedOpcode::PushFloat(value) => {
                    let result = emit_result(
                        Operation::Constant {
                            value: ConstantValue::Number(*value),
                        },
                        ValueType::Number,
                        &mut instructions,
                    );
                    stack.push(result);
                }
                DecodedOpcode::PushString(value) => {
                    let result = emit_result(
                        Operation::Constant {
                            value: ConstantValue::String(*value),
                        },
                        ValueType::String,
                        &mut instructions,
                    );
                    stack.push(result);
                }
                DecodedOpcode::PushType(value) => {
                    let result = emit_result(
                        Operation::Constant {
                            value: ConstantValue::Type(*value),
                        },
                        ValueType::Type,
                        &mut instructions,
                    );
                    stack.push(result);
                }
                DecodedOpcode::Load(Reference::Null) => {
                    let result = emit_result(
                        Operation::Constant {
                            value: ConstantValue::Null,
                        },
                        ValueType::Null,
                        &mut instructions,
                    );
                    stack.push(result);
                }
                DecodedOpcode::Load(reference) => {
                    let result = emit_result(
                        Operation::Load {
                            place: place(reference, spec, decoded_instruction.offset)?,
                        },
                        ValueType::Dynamic,
                        &mut instructions,
                    );
                    stack.push(result);
                }
                DecodedOpcode::Assign(reference) => {
                    let value = pop(&mut stack, 1, decoded_instruction.offset)?[0];
                    instructions.push(Instruction {
                        result: None,
                        result_type: None,
                        operation: Operation::Store {
                            place: place(reference, spec, decoded_instruction.offset)?,
                            value,
                        },
                        span,
                    });
                    stack.push(value);
                }
                DecodedOpcode::Binary(operation) => {
                    let values = pop(&mut stack, 2, decoded_instruction.offset)?;
                    let ty = match operation {
                        BinaryOperation::Equal
                        | BinaryOperation::NotEqual
                        | BinaryOperation::Less
                        | BinaryOperation::LessEqual
                        | BinaryOperation::Greater
                        | BinaryOperation::GreaterEqual => ValueType::Number,
                        _ => ValueType::Dynamic,
                    };
                    let result = emit_result(
                        Operation::Binary {
                            operation: *operation,
                            lhs: values[0],
                            rhs: values[1],
                        },
                        ty,
                        &mut instructions,
                    );
                    stack.push(result);
                }
                DecodedOpcode::Pop => {
                    let value = pop(&mut stack, 1, decoded_instruction.offset)?[0];
                    instructions.push(Instruction {
                        result: None,
                        result_type: None,
                        operation: Operation::Discard { value },
                        span,
                    });
                }
                DecodedOpcode::CallGlobal {
                    procedure,
                    argument_kind,
                    argument_count,
                } => {
                    if *procedure >= spec.procedure_count {
                        return Err(MirLoweringError::InvalidProcedure {
                            offset: decoded_instruction.offset,
                            procedure: *procedure,
                        });
                    }
                    let values = pop(
                        &mut stack,
                        *argument_count as usize,
                        decoded_instruction.offset,
                    )?;
                    let arguments =
                        call_arguments(*argument_kind, values, decoded_instruction.offset)?;
                    let result = emit_result(
                        Operation::Call {
                            target: CallTarget::Global(*procedure),
                            arguments,
                        },
                        ValueType::Dynamic,
                        &mut instructions,
                    );
                    stack.push(result);
                }
                DecodedOpcode::Jump(target) => {
                    explicit_terminator = Some(Terminator::Jump {
                        target: block_ids[target],
                        arguments: edge_arguments(&stack, heights[target]),
                    });
                }
                DecodedOpcode::JumpIfFalse(target) => {
                    let condition = pop(&mut stack, 1, decoded_instruction.offset)?[0];
                    explicit_terminator = Some(Terminator::Branch {
                        condition,
                        when_true: block_ids[&decoded_instruction.end_offset],
                        true_arguments: edge_arguments(
                            &stack,
                            heights[&decoded_instruction.end_offset],
                        ),
                        when_false: block_ids[target],
                        false_arguments: edge_arguments(&stack, heights[target]),
                    });
                }
                DecodedOpcode::Return => {
                    let value = pop(&mut stack, 1, decoded_instruction.offset)?[0];
                    explicit_terminator = Some(Terminator::Return { value });
                }
                DecodedOpcode::OpenDream { opcode, operands } => {
                    for operand in operands {
                        if let DecodedOperand::Reference(reference) = operand {
                            validate_decoded_reference(
                                reference,
                                spec,
                                decoded_instruction.offset,
                            )?;
                        }
                    }
                    let encoded = operands.iter().map(mir_operand).collect::<Vec<_>>();
                    let target = operands.iter().rev().find_map(|operand| match operand {
                        DecodedOperand::Integer {
                            kind: OperandKind::Label,
                            value,
                        } => Some(*value),
                        _ => None,
                    });
                    let branch = matches!(
                        opcode,
                        OpenDreamOpcode::BooleanAnd
                            | OpenDreamOpcode::BooleanOr
                            | OpenDreamOpcode::SwitchCase
                            | OpenDreamOpcode::SwitchCaseRange
                            | OpenDreamOpcode::JumpIfNull
                            | OpenDreamOpcode::JumpIfNullNoPop
                            | OpenDreamOpcode::JumpIfTrueReference
                            | OpenDreamOpcode::JumpIfFalseReference
                            | OpenDreamOpcode::JumpIfReferenceFalse
                            | OpenDreamOpcode::SwitchOnFloat
                            | OpenDreamOpcode::SwitchOnString
                            | OpenDreamOpcode::Enumerate
                            | OpenDreamOpcode::EnumerateAssoc
                            | OpenDreamOpcode::EnumerateNoAssign
                    );
                    if branch {
                        let target = target.expect("branch target");
                        let mut fallthrough_stack = stack.clone();
                        let mut target_stack = stack.clone();
                        let input_count = match opcode {
                            OpenDreamOpcode::BooleanAnd
                            | OpenDreamOpcode::BooleanOr
                            | OpenDreamOpcode::SwitchOnFloat
                            | OpenDreamOpcode::SwitchOnString
                            | OpenDreamOpcode::JumpIfNull => 1,
                            OpenDreamOpcode::SwitchCase => 2,
                            OpenDreamOpcode::SwitchCaseRange => 3,
                            OpenDreamOpcode::JumpIfTrueReference
                            | OpenDreamOpcode::JumpIfFalseReference
                            | OpenDreamOpcode::JumpIfReferenceFalse
                            | OpenDreamOpcode::Enumerate
                            | OpenDreamOpcode::EnumerateAssoc => decoded_reference_cost(operands),
                            _ => 0,
                        };
                        let inputs =
                            pop(&mut stack.clone(), input_count, decoded_instruction.offset)?;
                        let mut condition = None;
                        match opcode {
                            OpenDreamOpcode::BooleanAnd | OpenDreamOpcode::BooleanOr => {
                                fallthrough_stack.pop();
                            }
                            OpenDreamOpcode::SwitchCase => {
                                let switch = fallthrough_stack[fallthrough_stack.len() - 2];
                                fallthrough_stack.truncate(fallthrough_stack.len() - 2);
                                fallthrough_stack.push(switch);
                                target_stack.truncate(target_stack.len() - 2);
                            }
                            OpenDreamOpcode::SwitchCaseRange => {
                                let switch = fallthrough_stack[fallthrough_stack.len() - 3];
                                fallthrough_stack.truncate(fallthrough_stack.len() - 3);
                                fallthrough_stack.push(switch);
                                target_stack.truncate(target_stack.len() - 3);
                            }
                            OpenDreamOpcode::SwitchOnFloat
                            | OpenDreamOpcode::SwitchOnString
                            | OpenDreamOpcode::JumpIfNull => {
                                target_stack.pop();
                            }
                            OpenDreamOpcode::JumpIfTrueReference
                            | OpenDreamOpcode::JumpIfFalseReference => {
                                let value = emit_result(
                                    Operation::PeekReference {
                                        reference: encoded
                                            .iter()
                                            .find(|operand| {
                                                matches!(
                                                    operand,
                                                    OpenDreamOperand::Reference { .. }
                                                )
                                            })
                                            .expect("reference branch operand")
                                            .clone(),
                                        inputs: inputs.clone(),
                                    },
                                    ValueType::Dynamic,
                                    &mut instructions,
                                );
                                target_stack.truncate(target_stack.len() - input_count);
                                target_stack.push(value);
                                condition = Some(value);
                            }
                            OpenDreamOpcode::JumpIfReferenceFalse => {
                                fallthrough_stack.truncate(fallthrough_stack.len() - input_count);
                                target_stack.truncate(target_stack.len() - input_count);
                            }
                            OpenDreamOpcode::Enumerate | OpenDreamOpcode::EnumerateAssoc => {
                                fallthrough_stack.truncate(fallthrough_stack.len() - input_count);
                            }
                            _ => {}
                        };
                        explicit_terminator = Some(Terminator::OpenDreamBranch {
                            opcode: *opcode as u8,
                            operands: encoded,
                            inputs,
                            condition,
                            fallthrough: block_ids[&decoded_instruction.end_offset],
                            fallthrough_arguments: edge_arguments(
                                &fallthrough_stack,
                                heights[&decoded_instruction.end_offset],
                            ),
                            target: block_ids[&target],
                            target_arguments: edge_arguments(&target_stack, heights[&target]),
                        });
                    } else if *opcode == OpenDreamOpcode::Spawn {
                        let delay = pop(&mut stack, 1, decoded_instruction.offset)?[0];
                        explicit_terminator = Some(Terminator::Spawn {
                            delay,
                            body: block_ids[&decoded_instruction.end_offset],
                            body_arguments: edge_arguments(
                                &stack,
                                heights[&decoded_instruction.end_offset],
                            ),
                            continuation: block_ids[&target.expect("spawn target")],
                            continuation_arguments: edge_arguments(
                                &stack,
                                heights[&target.expect("spawn target")],
                            ),
                        });
                    } else if *opcode == OpenDreamOpcode::Throw {
                        let value = pop(&mut stack, 1, decoded_instruction.offset)?[0];
                        explicit_terminator = Some(Terminator::Throw { value });
                    } else if *opcode == OpenDreamOpcode::ReturnFloat {
                        let value = operands
                            .iter()
                            .find_map(|operand| match operand {
                                DecodedOperand::Float(value) => Some(*value),
                                _ => None,
                            })
                            .expect("return float operand");
                        let result = emit_result(
                            Operation::Constant {
                                value: ConstantValue::Number(value),
                            },
                            ValueType::Number,
                            &mut instructions,
                        );
                        explicit_terminator = Some(Terminator::Return { value: result });
                    } else if *opcode == OpenDreamOpcode::ReturnReferenceValue {
                        let inputs = pop(
                            &mut stack,
                            decoded_reference_cost(operands),
                            decoded_instruction.offset,
                        )?;
                        let result = emit_result(
                            Operation::OpenDream {
                                opcode: *opcode as u8,
                                operands: encoded,
                                inputs,
                                output_count: 1,
                            },
                            ValueType::Dynamic,
                            &mut instructions,
                        );
                        explicit_terminator = Some(Terminator::Return { value: result });
                    } else if *opcode == OpenDreamOpcode::Error {
                        explicit_terminator = Some(Terminator::Unreachable);
                    } else if matches!(
                        opcode,
                        OpenDreamOpcode::Call
                            | OpenDreamOpcode::DereferenceCall
                            | OpenDreamOpcode::CallStatement
                    ) {
                        let (consumed, _) = contextual_stack_effect(
                            instruction_index
                                .checked_sub(1)
                                .map(|previous| &decoded_block[previous]),
                            decoded_instruction,
                            stack.len(),
                        );
                        let inputs = pop(&mut stack, consumed, decoded_instruction.offset)?;
                        let argument_kind = operands
                            .iter()
                            .find_map(|operand| match operand {
                                DecodedOperand::Byte(value) => Some(*value),
                                _ => None,
                            })
                            .expect("call argument type operand");
                        let argument_slots = operands
                            .iter()
                            .find_map(|operand| match operand {
                                DecodedOperand::Integer {
                                    kind: OperandKind::StackDelta,
                                    value,
                                } => Some(*value as usize),
                                _ => None,
                            })
                            .expect("call stack delta operand");
                        let (target, argument_values) = match opcode {
                            OpenDreamOpcode::DereferenceCall => {
                                let receiver =
                                    *inputs.first().ok_or(MirLoweringError::StackUnderflow {
                                        offset: decoded_instruction.offset,
                                        needed: 1,
                                        available: 0,
                                    })?;
                                let name = operands
                                    .iter()
                                    .find_map(|operand| match operand {
                                        DecodedOperand::Integer {
                                            kind: OperandKind::String,
                                            value,
                                        } => Some(*value),
                                        _ => None,
                                    })
                                    .expect("dereference call name");
                                (CallTarget::Virtual { receiver, name }, inputs[1..].to_vec())
                            }
                            OpenDreamOpcode::CallStatement => {
                                let pair_kind = call_statement_pair_kind(
                                    instruction_index
                                        .checked_sub(1)
                                        .map(|previous| &decoded_block[previous]),
                                    argument_slots,
                                );
                                let (argument_values, call_values) =
                                    inputs.split_at(argument_slots);
                                // A `call(source, procedure)(args)` tuple can cross a
                                // branch and arrive as block parameters. In that case
                                // the immediate preceding-opcode heuristic cannot see
                                // the pair, and generic stack accounting mistakes the
                                // procedure name for the sole argument. The compiler
                                // places such a joined call at the block entry; recover
                                // the displaced first argument from the preserved stack.
                                let joined_pair = if pair_kind.is_none()
                                    && instruction_index == 0
                                    && call_values.len() == 1
                                    && !stack.is_empty()
                                    && joined_call_blocks.contains(offset)
                                {
                                    let source = call_values[0];
                                    let (procedure, recovered_arguments) = if argument_slots == 0 {
                                        let procedure =
                                            pop(&mut stack, 1, decoded_instruction.offset)?[0];
                                        (procedure, Vec::new())
                                    } else {
                                        let procedure = *argument_values.last().unwrap();
                                        let mut recovered_arguments =
                                            pop(&mut stack, 1, decoded_instruction.offset)?;
                                        recovered_arguments.extend_from_slice(
                                            &argument_values[..argument_values.len() - 1],
                                        );
                                        (procedure, recovered_arguments)
                                    };
                                    Some((source, procedure, recovered_arguments))
                                } else {
                                    None
                                };
                                if let Some((source, procedure, recovered_arguments)) = joined_pair
                                {
                                    (
                                        CallTarget::StatementPair { source, procedure },
                                        recovered_arguments,
                                    )
                                } else {
                                    let target = match call_values {
                                        [procedure] => CallTarget::Dynamic(*procedure),
                                        [symbol, library]
                                            if pair_kind
                                                == Some(CallStatementPairKind::External) =>
                                        {
                                            CallTarget::External {
                                                library: *library,
                                                symbol: *symbol,
                                            }
                                        }
                                        [procedure, source] => CallTarget::StatementPair {
                                            source: *source,
                                            procedure: *procedure,
                                        },
                                        _ => {
                                            return Err(MirLoweringError::Decode {
                                                offset: decoded_instruction.offset,
                                                opcode: Some(*opcode as u8),
                                                message: "CallStatement has invalid callable tuple"
                                                    .into(),
                                            })
                                        }
                                    };
                                    (target, argument_values.to_vec())
                                }
                            }
                            OpenDreamOpcode::Call => {
                                let reference = operands
                                    .iter()
                                    .find_map(|operand| match operand {
                                        DecodedOperand::Reference(reference) => Some(reference),
                                        _ => None,
                                    })
                                    .expect("call reference");
                                let reference_cost = decoded_reference_cost(operands);
                                let (reference_values, argument_values) =
                                    inputs.split_at(reference_cost);
                                let target = match reference {
                                    Reference::GlobalProc(procedure) => {
                                        CallTarget::Global(*procedure)
                                    }
                                    Reference::SuperProc => CallTarget::ParentCurrent,
                                    Reference::SelfValue => CallTarget::CurrentSource,
                                    Reference::SrcProc(name) => {
                                        CallTarget::VirtualSource { name: *name }
                                    }
                                    Reference::Field(name) if reference_values.len() == 1 => {
                                        CallTarget::Virtual {
                                            receiver: reference_values[0],
                                            name: *name,
                                        }
                                    }
                                    Reference::Argument(_)
                                    | Reference::Local(_)
                                    | Reference::Global(_) => {
                                        let callable = emit_result(
                                            Operation::Load {
                                                place: place(
                                                    reference,
                                                    spec,
                                                    decoded_instruction.offset,
                                                )?,
                                            },
                                            ValueType::Dynamic,
                                            &mut instructions,
                                        );
                                        CallTarget::Dynamic(callable)
                                    }
                                    _ => {
                                        return Err(MirLoweringError::Decode {
                                            offset: decoded_instruction.offset,
                                            opcode: Some(*opcode as u8),
                                            message: format!(
                                            "call reference {reference:?} has no semantic target"
                                        ),
                                        })
                                    }
                                };
                                (target, argument_values.to_vec())
                            }
                            _ => unreachable!(),
                        };
                        let arguments = call_arguments(
                            argument_kind,
                            argument_values,
                            decoded_instruction.offset,
                        )?;
                        let result = emit_result(
                            Operation::Call { target, arguments },
                            ValueType::Dynamic,
                            &mut instructions,
                        );
                        stack.push(result);
                    } else if let Some(operation) = unary_operation(*opcode) {
                        let value = pop(&mut stack, 1, decoded_instruction.offset)?[0];
                        let result_type = match operation {
                            UnaryOperation::BooleanNot
                            | UnaryOperation::IsNull
                            | UnaryOperation::Length => ValueType::Number,
                            _ => ValueType::Dynamic,
                        };
                        let result = emit_result(
                            Operation::Unary { operation, value },
                            result_type,
                            &mut instructions,
                        );
                        stack.push(result);
                    } else if *opcode == OpenDreamOpcode::CreateList {
                        let count = operands
                            .iter()
                            .find_map(|operand| match operand {
                                DecodedOperand::Integer {
                                    kind: OperandKind::ListSize,
                                    value,
                                } => Some(*value as usize),
                                _ => None,
                            })
                            .expect("CreateList list-size operand");
                        let values = pop(&mut stack, count, decoded_instruction.offset)?;
                        let result = emit_result(
                            Operation::CreateList { values },
                            ValueType::Dynamic,
                            &mut instructions,
                        );
                        stack.push(result);
                    } else if *opcode == OpenDreamOpcode::FormatString {
                        let template = operands
                            .iter()
                            .find_map(|operand| match operand {
                                DecodedOperand::Integer {
                                    kind: OperandKind::String,
                                    value,
                                } => Some(*value),
                                _ => None,
                            })
                            .expect("FormatString template operand");
                        let count = operands
                            .iter()
                            .find_map(|operand| match operand {
                                DecodedOperand::Integer {
                                    kind: OperandKind::FormatCount,
                                    value,
                                } => Some(*value as usize),
                                _ => None,
                            })
                            .expect("FormatString format-count operand");
                        let values = pop(&mut stack, count, decoded_instruction.offset)?;
                        let result = emit_result(
                            Operation::FormatString { template, values },
                            ValueType::String,
                            &mut instructions,
                        );
                        stack.push(result);
                    } else if *opcode == OpenDreamOpcode::AssignNoPush
                        && operands.len() == 1
                        && matches!(operands[0], DecodedOperand::Reference(_))
                    {
                        let DecodedOperand::Reference(reference) = &operands[0] else {
                            unreachable!()
                        };
                        match place(reference, spec, decoded_instruction.offset) {
                            Ok(place) => {
                                let value = pop(&mut stack, 1, decoded_instruction.offset)?[0];
                                instructions.push(Instruction {
                                    result: None,
                                    result_type: None,
                                    operation: Operation::Store { place, value },
                                    span,
                                });
                            }
                            Err(MirLoweringError::UnsupportedReference { .. }) => {
                                let (consumed, produced) = contextual_stack_effect(
                                    instruction_index
                                        .checked_sub(1)
                                        .map(|previous| &decoded_block[previous]),
                                    decoded_instruction,
                                    stack.len(),
                                );
                                let inputs = pop(&mut stack, consumed, decoded_instruction.offset)?;
                                instructions.push(Instruction {
                                    result: None,
                                    result_type: None,
                                    operation: Operation::OpenDream {
                                        opcode: *opcode as u8,
                                        operands: encoded,
                                        inputs,
                                        output_count: produced as u16,
                                    },
                                    span,
                                });
                            }
                            Err(error) => return Err(error),
                        }
                    } else {
                        let (consumed, produced) = contextual_stack_effect(
                            instruction_index
                                .checked_sub(1)
                                .map(|previous| &decoded_block[previous]),
                            decoded_instruction,
                            stack.len(),
                        );
                        let inputs = pop(&mut stack, consumed, decoded_instruction.offset)?;
                        let operation = Operation::OpenDream {
                            opcode: *opcode as u8,
                            operands: encoded,
                            inputs,
                            output_count: produced as u16,
                        };
                        if produced == 0 {
                            instructions.push(Instruction {
                                result: None,
                                result_type: None,
                                operation,
                                span,
                            });
                        } else {
                            let tuple_type = ValueType::Tuple(vec![ValueType::Dynamic; produced]);
                            let tuple = emit_result(operation, tuple_type, &mut instructions);
                            for index in 0..produced {
                                let value = emit_result(
                                    Operation::TupleElement {
                                        tuple,
                                        index: index as u16,
                                    },
                                    ValueType::Dynamic,
                                    &mut instructions,
                                );
                                stack.push(value);
                            }
                        }
                    }
                }
            }
        }
        let terminator = if let Some(terminator) = explicit_terminator {
            terminator
        } else {
            let end = decoded_block.last().map_or(*offset, |item| item.end_offset);
            if let Some(target) = block_ids.get(&end) {
                Terminator::Jump {
                    target: *target,
                    arguments: edge_arguments(&stack, heights[&end]),
                }
            } else {
                let value = ValueId(next_value);
                next_value += 1;
                instructions.push(Instruction {
                    result: Some(value),
                    result_type: Some(ValueType::Dynamic),
                    operation: Operation::OpenDream {
                        opcode: OpenDreamOpcode::PushReferenceValue as u8,
                        operands: vec![OpenDreamOperand::Reference {
                            kind: 2,
                            payload: None,
                        }],
                        inputs: Vec::new(),
                        output_count: 1,
                    },
                    span: BytecodeSpan { start: end, end },
                });
                Terminator::Return { value }
            }
        };
        let exception = handler_at[offset]
            .as_ref()
            .map(|(target, depth, local)| ExceptionEdge {
                target: block_ids[target],
                arguments: block_parameters
                    .iter()
                    .take(*depth)
                    .map(|p| p.value)
                    .collect(),
                exception_local: *local,
            });
        blocks.push(BasicBlock {
            id: block_ids[offset],
            bytecode_offset: *offset,
            parameters: block_parameters,
            instructions,
            terminator,
            exception,
        });
    }

    let procedure = mir::Procedure {
        id: spec.id,
        name: spec.name.clone(),
        argument_count: spec.argument_count,
        parameters: spec
            .parameter_names
            .iter()
            .cloned()
            .map(|name| mir::ParameterMetadata {
                name,
                default: None,
            })
            .collect(),
        local_count: spec.local_count,
        entry: BlockId(0),
        blocks,
    };
    mir::verify(&procedure).map_err(MirLoweringError::Verification)?;
    Ok(procedure)
}

fn unary_operation(opcode: OpenDreamOpcode) -> Option<UnaryOperation> {
    Some(match opcode {
        OpenDreamOpcode::BooleanNot => UnaryOperation::BooleanNot,
        OpenDreamOpcode::Negate => UnaryOperation::Negate,
        OpenDreamOpcode::BitNot => UnaryOperation::BitNot,
        OpenDreamOpcode::IsNull => UnaryOperation::IsNull,
        OpenDreamOpcode::Length => UnaryOperation::Length,
        OpenDreamOpcode::Abs => UnaryOperation::Abs,
        OpenDreamOpcode::Sqrt => UnaryOperation::Sqrt,
        OpenDreamOpcode::Sin => UnaryOperation::Sin,
        OpenDreamOpcode::Cos => UnaryOperation::Cos,
        OpenDreamOpcode::Tan => UnaryOperation::Tan,
        OpenDreamOpcode::ArcSin => UnaryOperation::ArcSin,
        OpenDreamOpcode::ArcCos => UnaryOperation::ArcCos,
        OpenDreamOpcode::ArcTan => UnaryOperation::ArcTan,
        OpenDreamOpcode::LogE => UnaryOperation::NaturalLog,
        _ => return None,
    })
}

fn call_arguments(
    kind: u8,
    values: Vec<ValueId>,
    offset: u32,
) -> Result<mir::CallArguments, MirLoweringError> {
    Ok(match kind {
        0 if values.is_empty() => mir::CallArguments::None,
        1 => mir::CallArguments::Positional(values),
        2 if values.len() % 2 == 0 => mir::CallArguments::Keyed(
            values
                .chunks_exact(2)
                .map(|pair| (pair[0], pair[1]))
                .collect(),
        ),
        3 if values.len() == 1 => mir::CallArguments::ArgList(values[0]),
        4 if values.is_empty() => mir::CallArguments::ForwardCurrent,
        0..=4 => {
            return Err(MirLoweringError::Decode {
                offset,
                opcode: Some(OpenDreamOpcode::Call as u8),
                message: format!(
                    "call argument form {kind} has {} stack values",
                    values.len()
                ),
            });
        }
        _ => {
            return Err(MirLoweringError::Decode {
                offset,
                opcode: Some(OpenDreamOpcode::Call as u8),
                message: format!("unknown call argument form {kind}"),
            });
        }
    })
}

fn empty_procedure(spec: &ProcedureSpec) -> mir::Procedure {
    let value = ValueId(0);
    mir::Procedure {
        id: spec.id,
        name: spec.name.clone(),
        argument_count: spec.argument_count,
        parameters: spec
            .parameter_names
            .iter()
            .cloned()
            .map(|name| mir::ParameterMetadata {
                name,
                default: None,
            })
            .collect(),
        local_count: spec.local_count,
        entry: BlockId(0),
        blocks: vec![BasicBlock {
            id: BlockId(0),
            bytecode_offset: 0,
            parameters: vec![],
            instructions: vec![Instruction {
                result: Some(value),
                result_type: Some(ValueType::Null),
                operation: Operation::Constant {
                    value: ConstantValue::Null,
                },
                span: BytecodeSpan { start: 0, end: 0 },
            }],
            terminator: Terminator::Return { value },
            exception: None,
        }],
    }
}
