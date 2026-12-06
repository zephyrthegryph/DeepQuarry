//! Verified, control-flow-oriented IR shared by bytecode and future source frontends.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct BlockId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ValueId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BytecodeSpan {
    pub start: u32,
    pub end: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ValueType {
    Dynamic,
    Null,
    Number,
    String,
    Object(Option<u32>),
    Resource,
    Procedure,
    Type,
    Tuple(Vec<ValueType>),
}

impl ValueType {
    pub fn accepts(&self, actual: &Self) -> bool {
        self == &Self::Dynamic || actual == &Self::Dynamic || self == actual
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockParameter {
    pub value: ValueId,
    pub ty: ValueType,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Place {
    Argument(u8),
    Local(u8),
    Global(u32),
    Field { object: ValueId, name: u32 },
    Index { collection: ValueId, key: ValueId },
}

impl Place {
    pub fn values(&self) -> Vec<ValueId> {
        match self {
            Self::Field { object, .. } => vec![*object],
            Self::Index { collection, key } => vec![*collection, *key],
            _ => vec![],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BinaryOperation {
    Add,
    Subtract,
    Multiply,
    Divide,
    Modulus,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnaryOperation {
    BooleanNot,
    Negate,
    BitNot,
    IsNull,
    Length,
    Abs,
    Sqrt,
    Sin,
    Cos,
    Tan,
    ArcSin,
    ArcCos,
    ArcTan,
    NaturalLog,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CallTarget {
    Global(u32),
    Virtual {
        receiver: ValueId,
        name: u32,
    },
    VirtualSource {
        name: u32,
    },
    Parent {
        name: u32,
    },
    ParentCurrent,
    CurrentSource,
    Dynamic(ValueId),
    DynamicOn {
        receiver: ValueId,
        procedure: ValueId,
    },
    /// Runtime-discriminated `call(a, b)`: object dispatch when `a` is an
    /// object and external-native dispatch when `a` is a string.
    StatementPair {
        source: ValueId,
        procedure: ValueId,
    },
    External {
        library: ValueId,
        symbol: ValueId,
    },
}

/// Exact DM call argument source. Keyed entries retain source order; a null
/// key denotes a positional argument in OpenDream's calling convention.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum CallArguments {
    None,
    Positional(Vec<ValueId>),
    Keyed(Vec<(ValueId, ValueId)>),
    ArgList(ValueId),
    ForwardCurrent,
}

impl CallArguments {
    pub fn values(&self) -> Vec<ValueId> {
        match self {
            Self::None | Self::ForwardCurrent => Vec::new(),
            Self::Positional(values) => values.clone(),
            Self::Keyed(entries) => entries
                .iter()
                .flat_map(|(key, value)| [*key, *value])
                .collect(),
            Self::ArgList(value) => vec![*value],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ConstantValue {
    Null,
    Number(f32),
    String(u32),
    Type(u32),
    Resource(u32),
    Procedure(u32),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum OpenDreamOperand {
    ArgumentType(u8),
    StackDelta(i32),
    Resource(u32),
    Type(u32),
    Procedure(u32),
    Enumerator(u32),
    Filter(u32),
    ListSize(u32),
    Integer(u32),
    Label(u32),
    String(u32),
    FormatCount(u32),
    PickCount(u32),
    ConcatCount(u32),
    Float(f32),
    Reference { kind: u8, payload: Option<u32> },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Operation {
    Constant {
        value: ConstantValue,
    },
    Load {
        place: Place,
    },
    Store {
        place: Place,
        value: ValueId,
    },
    Binary {
        operation: BinaryOperation,
        lhs: ValueId,
        rhs: ValueId,
    },
    Unary {
        operation: UnaryOperation,
        value: ValueId,
    },
    /// Construct a mutable DM list from values in source evaluation order.
    CreateList {
        values: Vec<ValueId>,
    },
    /// Apply OpenDream's pre-parsed format template to interpolated values.
    FormatString {
        template: u32,
        values: Vec<ValueId>,
    },
    Call {
        target: CallTarget,
        arguments: CallArguments,
    },
    Discard {
        value: ValueId,
    },
    /// A typed boundary for an OpenDream operation whose DM semantics are not
    /// one of MIR's portable primitives. Inputs and tuple arity make its stack
    /// contract explicit and verifier-visible.
    OpenDream {
        opcode: u8,
        operands: Vec<OpenDreamOperand>,
        inputs: Vec<ValueId>,
        output_count: u16,
    },
    TupleElement {
        tuple: ValueId,
        index: u16,
    },
    PeekReference {
        reference: OpenDreamOperand,
        inputs: Vec<ValueId>,
    },
}

impl Operation {
    pub fn values(&self) -> Vec<ValueId> {
        match self {
            Self::Constant { .. }
            | Self::Load {
                place: Place::Argument(_) | Place::Local(_) | Place::Global(_),
            } => vec![],
            Self::Load { place } => place.values(),
            Self::Store { place, value } => {
                let mut values = place.values();
                values.push(*value);
                values
            }
            Self::Binary { lhs, rhs, .. } => vec![*lhs, *rhs],
            Self::Unary { value, .. } => vec![*value],
            Self::CreateList { values } | Self::FormatString { values, .. } => values.clone(),
            Self::Call { target, arguments } => {
                let mut values = match target {
                    CallTarget::Virtual { receiver, .. } => vec![*receiver],
                    CallTarget::Dynamic(value) => vec![*value],
                    CallTarget::DynamicOn {
                        receiver,
                        procedure,
                    } => vec![*receiver, *procedure],
                    CallTarget::StatementPair { source, procedure } => vec![*source, *procedure],
                    CallTarget::External { library, symbol } => vec![*library, *symbol],
                    _ => vec![],
                };
                values.extend(arguments.values());
                values
            }
            Self::Discard { value } => vec![*value],
            Self::OpenDream { inputs, .. } => inputs.clone(),
            Self::TupleElement { tuple, .. } => vec![*tuple],
            Self::PeekReference { inputs, .. } => inputs.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Instruction {
    pub result: Option<ValueId>,
    pub result_type: Option<ValueType>,
    pub operation: Operation,
    pub span: BytecodeSpan,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Terminator {
    Jump {
        target: BlockId,
        arguments: Vec<ValueId>,
    },
    Branch {
        condition: ValueId,
        when_true: BlockId,
        true_arguments: Vec<ValueId>,
        when_false: BlockId,
        false_arguments: Vec<ValueId>,
    },
    Return {
        value: ValueId,
    },
    Unreachable,
    OpenDreamBranch {
        opcode: u8,
        operands: Vec<OpenDreamOperand>,
        inputs: Vec<ValueId>,
        condition: Option<ValueId>,
        fallthrough: BlockId,
        fallthrough_arguments: Vec<ValueId>,
        target: BlockId,
        target_arguments: Vec<ValueId>,
    },
    Spawn {
        delay: ValueId,
        body: BlockId,
        body_arguments: Vec<ValueId>,
        continuation: BlockId,
        continuation_arguments: Vec<ValueId>,
    },
    Throw {
        value: ValueId,
    },
}

impl Terminator {
    fn edges(&self) -> Vec<(BlockId, &[ValueId])> {
        match self {
            Self::Jump { target, arguments } => vec![(*target, arguments)],
            Self::Branch {
                when_true,
                true_arguments,
                when_false,
                false_arguments,
                ..
            } => {
                vec![(*when_true, true_arguments), (*when_false, false_arguments)]
            }
            Self::Return { .. } | Self::Unreachable => vec![],
            Self::OpenDreamBranch {
                fallthrough,
                fallthrough_arguments,
                target,
                target_arguments,
                ..
            } => vec![
                (*fallthrough, fallthrough_arguments),
                (*target, target_arguments),
            ],
            Self::Spawn {
                body,
                body_arguments,
                continuation,
                continuation_arguments,
                ..
            } => vec![
                (*body, body_arguments),
                (*continuation, continuation_arguments),
            ],
            Self::Throw { .. } => vec![],
        }
    }

    pub fn values(&self) -> Vec<ValueId> {
        match self {
            Self::Jump { arguments, .. } => arguments.clone(),
            Self::Branch {
                condition,
                true_arguments,
                false_arguments,
                ..
            } => {
                let mut values = vec![*condition];
                values.extend(true_arguments.iter().chain(false_arguments).copied());
                values
            }
            Self::Return { value } => vec![*value],
            Self::Unreachable => vec![],
            Self::OpenDreamBranch {
                inputs,
                condition,
                fallthrough_arguments,
                target_arguments,
                ..
            } => {
                let mut values = inputs.clone();
                values.extend(condition.iter().copied());
                values.extend(
                    fallthrough_arguments
                        .iter()
                        .chain(target_arguments)
                        .copied(),
                );
                values
            }
            Self::Spawn {
                delay,
                body_arguments,
                continuation_arguments,
                ..
            } => {
                let mut values = vec![*delay];
                values.extend(body_arguments.iter().chain(continuation_arguments).copied());
                values
            }
            Self::Throw { value } => vec![*value],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BasicBlock {
    pub id: BlockId,
    pub bytecode_offset: u32,
    pub parameters: Vec<BlockParameter>,
    pub instructions: Vec<Instruction>,
    pub terminator: Terminator,
    /// Active DM `try` unwind edge. Throwing operations transfer only the
    /// preserved pre-try stack values and optionally bind the exception local.
    pub exception: Option<ExceptionEdge>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExceptionEdge {
    pub target: BlockId,
    pub arguments: Vec<ValueId>,
    pub exception_local: Option<u8>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Procedure {
    pub id: u32,
    pub name: String,
    pub argument_count: u16,
    #[serde(default)]
    pub parameters: Vec<ParameterMetadata>,
    pub local_count: u16,
    pub entry: BlockId,
    pub blocks: Vec<BasicBlock>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParameterMetadata {
    pub name: String,
    /// OpenDream currently compiles default expressions into the procedure
    /// prologue. This slot preserves literal defaults when a frontend exposes
    /// them without requiring another MIR schema change.
    pub default: Option<ConstantValue>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Module {
    pub strings: Vec<String>,
    pub global_count: u32,
    pub type_count: u32,
    pub resource_count: u32,
    /// Original frontend procedure flags keyed by procedure id. OpenDream bit
    /// 5 is `DisableWaitfor`, which changes call scheduling semantics.
    #[serde(default)]
    pub procedure_attributes: BTreeMap<u32, u32>,
    pub procedures: Vec<Procedure>,
}

pub const GLOBAL_INIT_PROCEDURE_NAME: &str = "<global_init>";

impl Module {
    /// Returns the addressable synthetic procedure used to initialize globals.
    pub fn global_init_procedure(&self) -> Option<&Procedure> {
        self.procedures
            .iter()
            .find(|procedure| procedure.name == GLOBAL_INIT_PROCEDURE_NAME)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VerifyError {
    ParameterCount {
        expected: u16,
        actual: usize,
    },
    DuplicateBlock(BlockId),
    UnknownEntry(BlockId),
    DuplicateValue(ValueId),
    UndefinedValue {
        block: BlockId,
        value: ValueId,
    },
    UnknownTarget {
        block: BlockId,
        target: BlockId,
    },
    EdgeArity {
        block: BlockId,
        target: BlockId,
        expected: usize,
        actual: usize,
    },
    EdgeType {
        block: BlockId,
        target: BlockId,
        index: usize,
    },
    InvalidResultShape {
        block: BlockId,
    },
    InvalidArgument(u8),
    InvalidLocal(u8),
    InvalidGlobal(u32),
    InvalidProcedure(u32),
    InvalidConstant {
        block: BlockId,
    },
    InvalidOpenDreamResult {
        block: BlockId,
    },
    InvalidTupleElement {
        block: BlockId,
        index: u16,
    },
    InvalidString(u32),
    InvalidType(u32),
    InvalidResource(u32),
}

pub fn verify(procedure: &Procedure) -> Result<(), VerifyError> {
    if procedure.parameters.len() != procedure.argument_count as usize {
        return Err(VerifyError::ParameterCount {
            expected: procedure.argument_count,
            actual: procedure.parameters.len(),
        });
    }
    let blocks: BTreeMap<_, _> = procedure
        .blocks
        .iter()
        .map(|block| (block.id, block))
        .collect();
    if blocks.len() != procedure.blocks.len() {
        let mut seen = BTreeSet::new();
        let duplicate = procedure
            .blocks
            .iter()
            .find(|block| !seen.insert(block.id))
            .unwrap();
        return Err(VerifyError::DuplicateBlock(duplicate.id));
    }
    if !blocks.contains_key(&procedure.entry) {
        return Err(VerifyError::UnknownEntry(procedure.entry));
    }

    let mut definitions = BTreeMap::new();
    for block in &procedure.blocks {
        for parameter in &block.parameters {
            if definitions
                .insert(parameter.value, parameter.ty.clone())
                .is_some()
            {
                return Err(VerifyError::DuplicateValue(parameter.value));
            }
        }
        for instruction in &block.instructions {
            let expects_result = !matches!(
                &instruction.operation,
                Operation::Store { .. }
                    | Operation::Discard { .. }
                    | Operation::OpenDream {
                        output_count: 0,
                        ..
                    }
            );
            if instruction.result.is_some() != instruction.result_type.is_some()
                || instruction.result.is_some() != expects_result
            {
                return Err(VerifyError::InvalidResultShape { block: block.id });
            }
            if let Some(value) = instruction.result {
                if definitions
                    .insert(value, instruction.result_type.clone().unwrap())
                    .is_some()
                {
                    return Err(VerifyError::DuplicateValue(value));
                }
            }
            match &instruction.operation {
                Operation::Load {
                    place: Place::Argument(index),
                } if *index as u16 >= procedure.argument_count => {
                    return Err(VerifyError::InvalidArgument(*index));
                }
                Operation::Load {
                    place: Place::Local(index),
                }
                | Operation::Store {
                    place: Place::Local(index),
                    ..
                } if *index as u16 >= procedure.local_count => {
                    return Err(VerifyError::InvalidLocal(*index));
                }
                Operation::OpenDream {
                    operands,
                    output_count,
                    ..
                } => {
                    for operand in operands {
                        if let OpenDreamOperand::Reference {
                            kind: 8,
                            payload: Some(index),
                        } = operand
                        {
                            if *index >= procedure.argument_count as u32 {
                                return Err(VerifyError::InvalidArgument(*index as u8));
                            }
                        }
                        if let OpenDreamOperand::Reference {
                            kind: 9,
                            payload: Some(index),
                        } = operand
                        {
                            if *index >= procedure.local_count as u32 {
                                return Err(VerifyError::InvalidLocal(*index as u8));
                            }
                        }
                    }
                    let valid = match (&instruction.result_type, *output_count) {
                        (None, 0) => true,
                        (Some(ValueType::Tuple(items)), count) => items.len() == count as usize,
                        (Some(_), 1) => true,
                        _ => false,
                    };
                    if !valid {
                        return Err(VerifyError::InvalidOpenDreamResult { block: block.id });
                    }
                }
                Operation::PeekReference { reference, .. } => {
                    verify_procedure_operands(procedure, std::slice::from_ref(reference))?;
                }
                _ => {}
            }
        }
        if let Terminator::OpenDreamBranch { operands, .. } = &block.terminator {
            verify_procedure_operands(procedure, operands)?;
        }
    }

    for block in &procedure.blocks {
        let mut available: BTreeSet<_> = block
            .parameters
            .iter()
            .map(|parameter| parameter.value)
            .collect();
        for instruction in &block.instructions {
            for value in instruction.operation.values() {
                if !available.contains(&value) {
                    return Err(VerifyError::UndefinedValue {
                        block: block.id,
                        value,
                    });
                }
            }
            if let Operation::TupleElement { tuple, index } = &instruction.operation {
                match definitions.get(tuple) {
                    Some(ValueType::Tuple(items)) if (*index as usize) < items.len() => {}
                    _ => {
                        return Err(VerifyError::InvalidTupleElement {
                            block: block.id,
                            index: *index,
                        });
                    }
                }
            }
            if let Some(value) = instruction.result {
                available.insert(value);
            }
        }
        for value in block.terminator.values() {
            if !available.contains(&value) {
                return Err(VerifyError::UndefinedValue {
                    block: block.id,
                    value,
                });
            }
        }
        for (target, arguments) in block.terminator.edges() {
            let target_block = blocks.get(&target).ok_or(VerifyError::UnknownTarget {
                block: block.id,
                target,
            })?;
            if arguments.len() != target_block.parameters.len() {
                return Err(VerifyError::EdgeArity {
                    block: block.id,
                    target,
                    expected: target_block.parameters.len(),
                    actual: arguments.len(),
                });
            }
            for (index, (argument, parameter)) in
                arguments.iter().zip(&target_block.parameters).enumerate()
            {
                let actual = definitions
                    .get(argument)
                    .ok_or(VerifyError::UndefinedValue {
                        block: block.id,
                        value: *argument,
                    })?;
                if !parameter.ty.accepts(actual) {
                    return Err(VerifyError::EdgeType {
                        block: block.id,
                        target,
                        index,
                    });
                }
            }
        }
        if let Some(edge) = &block.exception {
            let target_block = blocks.get(&edge.target).ok_or(VerifyError::UnknownTarget {
                block: block.id,
                target: edge.target,
            })?;
            if edge.arguments.len() != target_block.parameters.len() {
                return Err(VerifyError::EdgeArity {
                    block: block.id,
                    target: edge.target,
                    expected: target_block.parameters.len(),
                    actual: edge.arguments.len(),
                });
            }
            if let Some(local) = edge.exception_local {
                if local as u16 >= procedure.local_count {
                    return Err(VerifyError::InvalidLocal(local));
                }
            }
            for value in &edge.arguments {
                if !available.contains(value) {
                    return Err(VerifyError::UndefinedValue {
                        block: block.id,
                        value: *value,
                    });
                }
            }
            for (index, (argument, parameter)) in edge
                .arguments
                .iter()
                .zip(&target_block.parameters)
                .enumerate()
            {
                let actual = definitions
                    .get(argument)
                    .ok_or(VerifyError::UndefinedValue {
                        block: block.id,
                        value: *argument,
                    })?;
                if !parameter.ty.accepts(actual) {
                    return Err(VerifyError::EdgeType {
                        block: block.id,
                        target: edge.target,
                        index,
                    });
                }
            }
        }
    }
    Ok(())
}

fn verify_procedure_operands(
    procedure: &Procedure,
    operands: &[OpenDreamOperand],
) -> Result<(), VerifyError> {
    for operand in operands {
        match operand {
            OpenDreamOperand::Reference {
                kind: 8,
                payload: Some(index),
            } if *index >= procedure.argument_count as u32 => {
                return Err(VerifyError::InvalidArgument(*index as u8));
            }
            OpenDreamOperand::Reference {
                kind: 9,
                payload: Some(index),
            } if *index >= procedure.local_count as u32 => {
                return Err(VerifyError::InvalidLocal(*index as u8));
            }
            _ => {}
        }
    }
    Ok(())
}

/// Verify cross-procedure and module-table references in addition to each
/// procedure's SSA/control-flow invariants.
pub fn verify_module(module: &Module) -> Result<(), VerifyError> {
    let procedure_ids: BTreeSet<_> = module
        .procedures
        .iter()
        .map(|procedure| procedure.id)
        .collect();
    for procedure in &module.procedures {
        verify(procedure)?;
        for block in &procedure.blocks {
            for instruction in &block.instructions {
                if let Operation::OpenDream {
                    opcode, operands, ..
                } = &instruction.operation
                {
                    // Prompt's `Type` operand is a DMValueType bitmask, not an
                    // index into the compiled object type table.
                    verify_open_dream_operands(module, &procedure_ids, operands, *opcode == 0x45)?;
                }
                if let Operation::PeekReference { reference, .. } = &instruction.operation {
                    verify_open_dream_operands(
                        module,
                        &procedure_ids,
                        std::slice::from_ref(reference),
                        false,
                    )?;
                }
                match &instruction.operation {
                    Operation::FormatString { template, .. }
                        if *template as usize >= module.strings.len() =>
                    {
                        return Err(VerifyError::InvalidString(*template));
                    }
                    Operation::Constant {
                        value: ConstantValue::String(id),
                    } if *id as usize >= module.strings.len() => {
                        return Err(VerifyError::InvalidConstant { block: block.id });
                    }
                    Operation::Constant {
                        value: ConstantValue::Type(id),
                    } if *id >= module.type_count => {
                        return Err(VerifyError::InvalidConstant { block: block.id });
                    }
                    Operation::Constant {
                        value: ConstantValue::Resource(id),
                    } if *id >= module.resource_count => {
                        return Err(VerifyError::InvalidConstant { block: block.id });
                    }
                    Operation::Constant {
                        value: ConstantValue::Procedure(id),
                    } if !procedure_ids.contains(id) => {
                        return Err(VerifyError::InvalidConstant { block: block.id });
                    }
                    Operation::Load {
                        place: Place::Global(id),
                    }
                    | Operation::Store {
                        place: Place::Global(id),
                        ..
                    } if *id >= module.global_count => {
                        return Err(VerifyError::InvalidGlobal(*id));
                    }
                    Operation::Call {
                        target: CallTarget::Global(id),
                        ..
                    } if !procedure_ids.contains(id) => {
                        return Err(VerifyError::InvalidProcedure(*id));
                    }
                    _ => {}
                }
            }
            if let Terminator::OpenDreamBranch { operands, .. } = &block.terminator {
                verify_open_dream_operands(module, &procedure_ids, operands, false)?;
            }
        }
    }
    Ok(())
}

fn verify_open_dream_operands(
    module: &Module,
    procedure_ids: &BTreeSet<u32>,
    operands: &[OpenDreamOperand],
    type_operands_are_masks: bool,
) -> Result<(), VerifyError> {
    for operand in operands {
        match operand {
            OpenDreamOperand::String(id) | OpenDreamOperand::Resource(id)
                if *id as usize >= module.strings.len() =>
            {
                return Err(VerifyError::InvalidString(*id));
            }
            OpenDreamOperand::Type(id) if !type_operands_are_masks && *id >= module.type_count => {
                return Err(VerifyError::InvalidType(*id));
            }
            OpenDreamOperand::Procedure(id) if !procedure_ids.contains(id) => {
                return Err(VerifyError::InvalidProcedure(*id));
            }
            OpenDreamOperand::Reference {
                kind: 10,
                payload: Some(id),
            } if *id >= module.global_count => return Err(VerifyError::InvalidGlobal(*id)),
            OpenDreamOperand::Reference {
                kind: 11,
                payload: Some(id),
            } if !procedure_ids.contains(id) => return Err(VerifyError::InvalidProcedure(*id)),
            OpenDreamOperand::Reference {
                kind: 12..=14,
                payload: Some(id),
            } if *id as usize >= module.strings.len() => {
                return Err(VerifyError::InvalidString(*id));
            }
            _ => {}
        }
    }
    Ok(())
}

impl Procedure {
    pub fn pretty(&self) -> String {
        let mut output = String::new();
        let _ = writeln!(
            output,
            "proc @{}#{}(args={}, locals={}) {{",
            self.name, self.id, self.argument_count, self.local_count
        );
        for block in &self.blocks {
            let params = block
                .parameters
                .iter()
                .map(|p| format!("%{}: {:?}", p.value.0, p.ty))
                .collect::<Vec<_>>()
                .join(", ");
            let _ = writeln!(
                output,
                "  bb{}({params}): // byte {}",
                block.id.0, block.bytecode_offset
            );
            for instruction in &block.instructions {
                if let Some(result) = instruction.result {
                    let _ = write!(output, "    %{} = ", result.0);
                } else {
                    output.push_str("    ");
                }
                let _ = writeln!(
                    output,
                    "{:?}; // bytes {}..{}",
                    instruction.operation, instruction.span.start, instruction.span.end
                );
            }
            let _ = writeln!(output, "    {:?}", block.terminator);
            if let Some(exception) = &block.exception {
                let _ = writeln!(output, "    unwind {:?}", exception);
            }
        }
        output.push_str("}\n");
        output
    }
}

impl fmt::Display for VerifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for VerifyError {}
