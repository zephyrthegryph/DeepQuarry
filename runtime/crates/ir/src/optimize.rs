//! Semantics-preserving optimization for verified MIR.

use std::collections::{BTreeMap, BTreeSet};

use crate::mir::{
    self, BinaryOperation, ConstantValue, Operation, UnaryOperation, ValueId, ValueType,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OptimizationStats {
    pub constants_folded: usize,
    pub branches_folded: usize,
    pub unreachable_blocks_removed: usize,
    pub constant_calls_inlined: usize,
    pub leaf_calls_inlined: usize,
    pub dead_values_simplified: usize,
}

pub fn optimize_module(module: &mir::Module) -> (mir::Module, OptimizationStats) {
    let mut optimized = module.clone();
    let stats = optimize_module_in_place(&mut optimized);
    (optimized, stats)
}

pub fn optimize_module_in_place(optimized: &mut mir::Module) -> OptimizationStats {
    let mut stats = OptimizationStats::default();
    inline_pure_leaf_calls(optimized, &mut stats);
    let constant_returns: BTreeMap<_, _> = optimized
        .procedures
        .iter()
        .filter_map(constant_return)
        .collect();
    for procedure in &mut optimized.procedures {
        for block in &mut procedure.blocks {
            let mut constants = BTreeMap::<ValueId, ConstantValue>::new();
            for instruction in &mut block.instructions {
                let was_constant_call = matches!(
                    instruction.operation,
                    Operation::Call {
                        target: mir::CallTarget::Global(_),
                        arguments: mir::CallArguments::None,
                    }
                );
                let replacement = match &instruction.operation {
                    Operation::Constant { value } => Some(value.clone()),
                    Operation::Binary {
                        operation,
                        lhs,
                        rhs,
                    } => constants
                        .get(lhs)
                        .zip(constants.get(rhs))
                        .and_then(|(lhs, rhs)| fold_binary(*operation, lhs, rhs)),
                    Operation::Unary { operation, value } => constants
                        .get(value)
                        .and_then(|value| fold_unary(*operation, value)),
                    Operation::Call {
                        target: mir::CallTarget::Global(procedure),
                        arguments: mir::CallArguments::None,
                    } => constant_returns.get(procedure).cloned(),
                    _ => None,
                };
                if let (Some(result), Some(value)) = (instruction.result, replacement) {
                    if !matches!(instruction.operation, Operation::Constant { .. }) {
                        instruction.operation = Operation::Constant {
                            value: value.clone(),
                        };
                        instruction.result_type = Some(constant_type(&value));
                        stats.constants_folded += 1;
                        if was_constant_call {
                            stats.constant_calls_inlined += 1;
                        }
                    }
                    constants.insert(result, value);
                } else if let Some(result) = instruction.result {
                    constants.remove(&result);
                }
            }
            let folded_branch = if let mir::Terminator::Branch {
                condition,
                when_true,
                true_arguments,
                when_false,
                false_arguments,
            } = &block.terminator
            {
                constants
                    .get(condition)
                    .and_then(constant_truth)
                    .map(|truthy| {
                        if truthy {
                            (*when_true, true_arguments.clone())
                        } else {
                            (*when_false, false_arguments.clone())
                        }
                    })
            } else {
                None
            };
            if let Some((target, arguments)) = folded_branch {
                block.terminator = mir::Terminator::Jump { target, arguments };
                stats.branches_folded += 1;
            }
        }
        let by_id: BTreeMap<_, _> = procedure
            .blocks
            .iter()
            .map(|block| (block.id, block))
            .collect();
        let mut reachable = BTreeSet::new();
        let mut pending = vec![procedure.entry];
        while let Some(block) = pending.pop() {
            if reachable.insert(block) {
                if let Some(current) = by_id.get(&block) {
                    pending.extend(successors(&current.terminator));
                    if let Some(exception) = &current.exception {
                        pending.push(exception.target);
                    }
                }
            }
        }
        let before = procedure.blocks.len();
        procedure
            .blocks
            .retain(|block| reachable.contains(&block.id));
        stats.unreachable_blocks_removed += before - procedure.blocks.len();
        simplify_dead_values(procedure, &mut stats);
    }
    stats
}

fn simplify_dead_values(procedure: &mut mir::Procedure, stats: &mut OptimizationStats) {
    // Value ids are allocated densely by the lowerer. A dense producer/live table
    // avoids hashing every operand in very large generated procedures. More
    // importantly, tracing from effectful roots finds an entire dead pure chain in
    // one pass; the previous repeated scan removed only its last instruction per
    // iteration and became quadratic for long chains.
    let max_value = procedure
        .blocks
        .iter()
        .flat_map(|block| {
            block
                .parameters
                .iter()
                .map(|parameter| parameter.value.0)
                .chain(
                    block
                        .instructions
                        .iter()
                        .filter_map(|instruction| instruction.result.map(|value| value.0)),
                )
        })
        .max();
    let Some(max_value) = max_value else {
        return;
    };
    let value_count = max_value as usize + 1;
    let mut producers = vec![None; value_count];
    for (block_index, block) in procedure.blocks.iter().enumerate() {
        for (instruction_index, instruction) in block.instructions.iter().enumerate() {
            if let Some(result) = instruction.result {
                producers[result.0 as usize] = Some((block_index, instruction_index));
            }
        }
    }

    let mut live = vec![false; value_count];
    let mut pending = Vec::new();
    let mark = |value: ValueId, live: &mut [bool], pending: &mut Vec<ValueId>| {
        let slot = &mut live[value.0 as usize];
        if !*slot {
            *slot = true;
            pending.push(value);
        }
    };

    // Effectful/non-removable operations and control-flow uses are liveness roots.
    // An eliminable result's operands become live only if that result is reached
    // while walking backwards from one of these roots.
    for block in &procedure.blocks {
        for instruction in &block.instructions {
            if instruction.result.is_none() || !operation_is_eliminable(&instruction.operation) {
                visit_operation_values(&instruction.operation, |value| {
                    mark(value, &mut live, &mut pending)
                });
            }
        }
        visit_terminator_values(&block.terminator, |value| {
            mark(value, &mut live, &mut pending)
        });
        if let Some(exception) = &block.exception {
            for &value in &exception.arguments {
                mark(value, &mut live, &mut pending);
            }
        }
    }
    while let Some(value) = pending.pop() {
        let Some((block, instruction)) = producers[value.0 as usize] else {
            continue;
        };
        let operation = &procedure.blocks[block].instructions[instruction].operation;
        if operation_is_eliminable(operation) {
            visit_operation_values(operation, |operand| mark(operand, &mut live, &mut pending));
        }
    }

    for block in &mut procedure.blocks {
        for instruction in &mut block.instructions {
            let dead = instruction
                .result
                .is_some_and(|result| !live[result.0 as usize])
                && operation_is_eliminable(&instruction.operation);
            if dead {
                instruction.operation = Operation::Constant {
                    value: ConstantValue::Null,
                };
                instruction.result_type = Some(ValueType::Null);
                stats.dead_values_simplified += 1;
            }
        }
    }
}

fn visit_operation_values(operation: &Operation, mut visit: impl FnMut(ValueId)) {
    let mut visit_place = |place: &mir::Place| match place {
        mir::Place::Field { object, .. } => visit(*object),
        mir::Place::Index { collection, key } => {
            visit(*collection);
            visit(*key);
        }
        _ => {}
    };
    match operation {
        Operation::Constant { .. }
        | Operation::Load {
            place: mir::Place::Argument(_) | mir::Place::Local(_) | mir::Place::Global(_),
        } => {}
        Operation::Load { place } => visit_place(place),
        Operation::Store { place, value } => {
            visit_place(place);
            visit(*value);
        }
        Operation::Binary { lhs, rhs, .. } => {
            visit(*lhs);
            visit(*rhs);
        }
        Operation::Unary { value, .. } | Operation::Discard { value } => visit(*value),
        Operation::CreateList { values } | Operation::FormatString { values, .. } => {
            values.iter().copied().for_each(&mut visit)
        }
        Operation::Call { target, arguments } => {
            match target {
                mir::CallTarget::Virtual { receiver, .. } => visit(*receiver),
                mir::CallTarget::Dynamic(value) => visit(*value),
                mir::CallTarget::DynamicOn {
                    receiver,
                    procedure,
                }
                | mir::CallTarget::StatementPair {
                    source: receiver,
                    procedure,
                } => {
                    visit(*receiver);
                    visit(*procedure);
                }
                mir::CallTarget::External { library, symbol } => {
                    visit(*library);
                    visit(*symbol);
                }
                _ => {}
            }
            match arguments {
                mir::CallArguments::Positional(arguments) => {
                    arguments.iter().copied().for_each(&mut visit)
                }
                mir::CallArguments::Keyed(arguments) => {
                    for &(key, value) in arguments {
                        visit(key);
                        visit(value);
                    }
                }
                mir::CallArguments::ArgList(value) => visit(*value),
                mir::CallArguments::None | mir::CallArguments::ForwardCurrent => {}
            }
        }
        Operation::OpenDream { inputs, .. } | Operation::PeekReference { inputs, .. } => {
            inputs.iter().copied().for_each(&mut visit)
        }
        Operation::TupleElement { tuple, .. } => visit(*tuple),
    }
}

fn visit_terminator_values(terminator: &mir::Terminator, mut visit: impl FnMut(ValueId)) {
    match terminator {
        mir::Terminator::Jump { arguments, .. } => arguments.iter().copied().for_each(&mut visit),
        mir::Terminator::Branch {
            condition,
            true_arguments,
            false_arguments,
            ..
        } => {
            visit(*condition);
            true_arguments.iter().copied().for_each(&mut visit);
            false_arguments.iter().copied().for_each(&mut visit);
        }
        mir::Terminator::Return { value } | mir::Terminator::Throw { value } => visit(*value),
        mir::Terminator::Spawn {
            delay,
            body_arguments,
            continuation_arguments,
            ..
        } => {
            visit(*delay);
            body_arguments.iter().copied().for_each(&mut visit);
            continuation_arguments.iter().copied().for_each(&mut visit);
        }
        mir::Terminator::OpenDreamBranch {
            inputs,
            condition,
            fallthrough_arguments,
            target_arguments,
            ..
        } => {
            inputs.iter().copied().for_each(&mut visit);
            condition.iter().copied().for_each(&mut visit);
            fallthrough_arguments.iter().copied().for_each(&mut visit);
            target_arguments.iter().copied().for_each(&mut visit);
        }
        mir::Terminator::Unreachable => {}
    }
}

fn operation_is_eliminable(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::Load {
            place: mir::Place::Argument(_) | mir::Place::Local(_)
        } | Operation::Binary {
            operation: BinaryOperation::Add
                | BinaryOperation::Subtract
                | BinaryOperation::Multiply
                | BinaryOperation::Equal
                | BinaryOperation::NotEqual
                | BinaryOperation::Less
                | BinaryOperation::LessEqual
                | BinaryOperation::Greater
                | BinaryOperation::GreaterEqual,
            ..
        } | Operation::Unary { .. }
            | Operation::Discard { .. }
    )
}

fn inline_pure_leaf_calls(module: &mut mir::Module, stats: &mut OptimizationStats) {
    let analysis = crate::analysis::analyze_module(module);
    let leaves: BTreeMap<_, _> = module
        .procedures
        .iter()
        .filter(|procedure| {
            analysis.procedures[&procedure.id]
                .effects
                .pure_non_suspending()
                && procedure.blocks.len() == 1
                && procedure.blocks[0].exception.is_none()
                && !matches!(
                    procedure.blocks[0].instructions.as_slice(),
                    [mir::Instruction {
                        operation: Operation::Constant { .. },
                        ..
                    }]
                )
        })
        .map(|procedure| (procedure.id, procedure.clone()))
        .collect();
    for procedure in &mut module.procedures {
        let mut next_value = procedure
            .blocks
            .iter()
            .flat_map(|block| {
                block
                    .parameters
                    .iter()
                    .map(|parameter| parameter.value.0)
                    .chain(
                        block
                            .instructions
                            .iter()
                            .filter_map(|instruction| instruction.result.map(|value| value.0)),
                    )
            })
            .max()
            .map_or(0, |value| value + 1);
        for block in &mut procedure.blocks {
            let mut rewritten = Vec::with_capacity(block.instructions.len());
            for instruction in std::mem::take(&mut block.instructions) {
                let replacement = match &instruction.operation {
                    Operation::Call {
                        target: mir::CallTarget::Global(target),
                        arguments,
                    } => leaves.get(target).and_then(|leaf| {
                        inline_leaf_instruction(&instruction, leaf, arguments, &mut next_value)
                    }),
                    _ => None,
                };
                if let Some(replacement) = replacement {
                    stats.leaf_calls_inlined += 1;
                    rewritten.extend(replacement);
                } else {
                    rewritten.push(instruction);
                }
            }
            block.instructions = rewritten;
        }
    }
}

fn inline_leaf_instruction(
    call: &mir::Instruction,
    leaf: &mir::Procedure,
    arguments: &mir::CallArguments,
    next_value: &mut u32,
) -> Option<Vec<mir::Instruction>> {
    let block = &leaf.blocks[0];
    let mir::Terminator::Return { value: returned } = block.terminator else {
        return None;
    };
    if block.instructions.last()?.result != Some(returned) || call.result.is_none() {
        return None;
    }
    let actuals = match arguments {
        mir::CallArguments::None if leaf.argument_count == 0 => vec![],
        mir::CallArguments::Positional(values) if values.len() == leaf.argument_count as usize => {
            values.clone()
        }
        _ => return None,
    };
    let mut values = BTreeMap::new();
    let mut result = Vec::new();
    for instruction in &block.instructions {
        let old_result = instruction.result?;
        if let Operation::Load {
            place: mir::Place::Argument(index),
        } = instruction.operation
        {
            values.insert(old_result, *actuals.get(index as usize)?);
            continue;
        }
        let operation = match &instruction.operation {
            Operation::Constant { value } => Operation::Constant {
                value: value.clone(),
            },
            Operation::Binary {
                operation,
                lhs,
                rhs,
            } => Operation::Binary {
                operation: *operation,
                lhs: *values.get(lhs)?,
                rhs: *values.get(rhs)?,
            },
            Operation::Unary { operation, value } => Operation::Unary {
                operation: *operation,
                value: *values.get(value)?,
            },
            _ => return None,
        };
        let new_result = if old_result == returned {
            call.result?
        } else {
            let value = mir::ValueId(*next_value);
            *next_value += 1;
            value
        };
        values.insert(old_result, new_result);
        result.push(mir::Instruction {
            result: Some(new_result),
            result_type: instruction.result_type.clone(),
            operation,
            span: call.span,
        });
    }
    (values.get(&returned) == call.result.as_ref()).then_some(result)
}

fn successors(terminator: &mir::Terminator) -> Vec<mir::BlockId> {
    match terminator {
        mir::Terminator::Jump { target, .. } => vec![*target],
        mir::Terminator::Branch {
            when_true,
            when_false,
            ..
        } => vec![*when_true, *when_false],
        mir::Terminator::OpenDreamBranch {
            fallthrough,
            target,
            ..
        } => vec![*fallthrough, *target],
        mir::Terminator::Spawn {
            body, continuation, ..
        } => vec![*body, *continuation],
        mir::Terminator::Return { .. }
        | mir::Terminator::Unreachable
        | mir::Terminator::Throw { .. } => vec![],
    }
}

fn constant_return(procedure: &mir::Procedure) -> Option<(u32, ConstantValue)> {
    if procedure.argument_count != 0 || procedure.blocks.len() != 1 {
        return None;
    }
    let block = &procedure.blocks[0];
    if block.exception.is_some() || block.instructions.len() != 1 {
        return None;
    }
    let instruction = &block.instructions[0];
    let mir::Terminator::Return { value } = block.terminator else {
        return None;
    };
    if instruction.result != Some(value) {
        return None;
    }
    match &instruction.operation {
        Operation::Constant { value } => Some((procedure.id, value.clone())),
        _ => None,
    }
}

fn constant_truth(value: &ConstantValue) -> Option<bool> {
    match value {
        ConstantValue::Null => Some(false),
        ConstantValue::Number(value) => Some(*value != 0.0),
        // Do not guess truth semantics for interned strings/resources/types.
        _ => None,
    }
}

fn fold_binary(
    operation: BinaryOperation,
    lhs: &ConstantValue,
    rhs: &ConstantValue,
) -> Option<ConstantValue> {
    let number = |value: &ConstantValue| match value {
        ConstantValue::Number(value) => Some(f64::from(*value)),
        ConstantValue::Null => Some(0.0),
        _ => None,
    };
    let (lhs, rhs) = (number(lhs)?, number(rhs)?);
    let result = match operation {
        BinaryOperation::Add => lhs + rhs,
        BinaryOperation::Subtract => lhs - rhs,
        BinaryOperation::Multiply => lhs * rhs,
        BinaryOperation::Divide if rhs != 0.0 => lhs / rhs,
        BinaryOperation::Modulus if rhs != 0.0 => lhs % rhs,
        BinaryOperation::Equal => (lhs == rhs) as u8 as f64,
        BinaryOperation::NotEqual => (lhs != rhs) as u8 as f64,
        BinaryOperation::Less => (lhs < rhs) as u8 as f64,
        BinaryOperation::LessEqual => (lhs <= rhs) as u8 as f64,
        BinaryOperation::Greater => (lhs > rhs) as u8 as f64,
        BinaryOperation::GreaterEqual => (lhs >= rhs) as u8 as f64,
        _ => return None,
    };
    // MIR numeric literals originate as OpenDream f32 constants. Only retain
    // a fold when the result is exactly representable by that serialized form.
    let narrowed = result as f32;
    (f64::from(narrowed) == result).then_some(ConstantValue::Number(narrowed))
}

fn fold_unary(operation: UnaryOperation, value: &ConstantValue) -> Option<ConstantValue> {
    let number = match value {
        ConstantValue::Number(value) => *value,
        ConstantValue::Null => 0.0,
        _ => return None,
    };
    let result = match operation {
        UnaryOperation::BooleanNot => (number == 0.0) as u8 as f32,
        UnaryOperation::Negate => -number,
        UnaryOperation::IsNull => matches!(value, ConstantValue::Null) as u8 as f32,
        UnaryOperation::Abs => number.abs(),
        UnaryOperation::Sqrt => number.sqrt(),
        UnaryOperation::Sin => number.to_radians().sin(),
        UnaryOperation::Cos => number.to_radians().cos(),
        UnaryOperation::Tan => number.to_radians().tan(),
        UnaryOperation::ArcSin => number.asin().to_degrees(),
        UnaryOperation::ArcCos => number.acos().to_degrees(),
        UnaryOperation::ArcTan => number.atan().to_degrees(),
        UnaryOperation::NaturalLog => number.ln(),
        UnaryOperation::BitNot => ((!(number as i32)) & 0x00ff_ffff) as f32,
        UnaryOperation::Length => return None,
    };
    Some(ConstantValue::Number(result))
}

fn constant_type(value: &ConstantValue) -> ValueType {
    match value {
        ConstantValue::Null => ValueType::Null,
        ConstantValue::Number(_) => ValueType::Number,
        ConstantValue::String(_) => ValueType::String,
        ConstantValue::Type(_) => ValueType::Type,
        ConstantValue::Resource(_) => ValueType::Resource,
        ConstantValue::Procedure(_) => ValueType::Procedure,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mir::*;

    #[test]
    fn folds_exact_arithmetic_but_preserves_runtime_errors() {
        let instruction = |result, operation| Instruction {
            result: Some(ValueId(result)),
            result_type: Some(ValueType::Dynamic),
            operation,
            span: BytecodeSpan { start: 0, end: 1 },
        };
        let procedure = Procedure {
            id: 0,
            name: "fold".into(),
            argument_count: 0,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                exception: None,
                instructions: vec![
                    instruction(
                        0,
                        Operation::Constant {
                            value: ConstantValue::Number(6.0),
                        },
                    ),
                    instruction(
                        1,
                        Operation::Constant {
                            value: ConstantValue::Number(7.0),
                        },
                    ),
                    instruction(
                        2,
                        Operation::Binary {
                            operation: BinaryOperation::Multiply,
                            lhs: ValueId(0),
                            rhs: ValueId(1),
                        },
                    ),
                    instruction(
                        3,
                        Operation::Constant {
                            value: ConstantValue::Number(0.0),
                        },
                    ),
                    instruction(
                        4,
                        Operation::Binary {
                            operation: BinaryOperation::Divide,
                            lhs: ValueId(2),
                            rhs: ValueId(3),
                        },
                    ),
                ],
                terminator: Terminator::Return { value: ValueId(2) },
            }],
        };
        let (module, stats) = optimize_module(&Module {
            procedures: vec![procedure],
            ..Default::default()
        });
        assert_eq!(stats.constants_folded, 1);
        assert!(module.procedures[0].blocks[0]
            .instructions
            .iter()
            .any(|instruction| matches!(
                instruction.operation,
                Operation::Constant {
                    value: ConstantValue::Number(42.0)
                }
            )));
        assert!(module.procedures[0].blocks[0]
            .instructions
            .iter()
            .any(|instruction| matches!(
                instruction.operation,
                Operation::Binary {
                    operation: BinaryOperation::Divide,
                    ..
                }
            )));
    }

    #[test]
    fn folds_only_proven_numeric_branch_conditions() {
        let procedure = Procedure {
            id: 1,
            name: "branch".into(),
            argument_count: 0,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                exception: None,
                instructions: vec![Instruction {
                    result: Some(ValueId(0)),
                    result_type: Some(ValueType::Number),
                    operation: Operation::Constant {
                        value: ConstantValue::Number(0.0),
                    },
                    span: BytecodeSpan { start: 0, end: 1 },
                }],
                terminator: Terminator::Branch {
                    condition: ValueId(0),
                    when_true: BlockId(1),
                    true_arguments: vec![],
                    when_false: BlockId(2),
                    false_arguments: vec![],
                },
            }],
        };
        let (module, stats) = optimize_module(&Module {
            procedures: vec![procedure],
            ..Default::default()
        });
        assert_eq!(stats.branches_folded, 1);
        assert!(matches!(
            module.procedures[0].blocks[0].terminator,
            Terminator::Jump {
                target: BlockId(2),
                ..
            }
        ));
    }

    #[test]
    fn inlines_only_exact_nullary_constant_callees() {
        let constant = Procedure {
            id: 10,
            name: "constant".into(),
            argument_count: 0,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                exception: None,
                instructions: vec![Instruction {
                    result: Some(ValueId(0)),
                    result_type: Some(ValueType::String),
                    operation: Operation::Constant {
                        value: ConstantValue::String(3),
                    },
                    span: BytecodeSpan { start: 0, end: 1 },
                }],
                terminator: Terminator::Return { value: ValueId(0) },
            }],
        };
        let caller = Procedure {
            id: 11,
            name: "caller".into(),
            argument_count: 0,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                exception: None,
                instructions: vec![Instruction {
                    result: Some(ValueId(1)),
                    result_type: Some(ValueType::String),
                    operation: Operation::Call {
                        target: CallTarget::Global(10),
                        arguments: CallArguments::None,
                    },
                    span: BytecodeSpan { start: 0, end: 1 },
                }],
                terminator: Terminator::Return { value: ValueId(1) },
            }],
        };
        let (module, stats) = optimize_module(&Module {
            strings: vec![String::new(); 4],
            procedures: vec![constant, caller],
            ..Default::default()
        });
        assert_eq!(stats.constant_calls_inlined, 1);
        assert!(matches!(
            module.procedures[1].blocks[0].instructions[0].operation,
            Operation::Constant {
                value: ConstantValue::String(3)
            }
        ));
        crate::mir::verify_module(&module).unwrap();
    }

    #[test]
    fn unreachable_pruning_preserves_verified_exception_targets() {
        let constant = |id, value| Instruction {
            result: Some(ValueId(id)),
            result_type: Some(ValueType::Number),
            operation: Operation::Constant {
                value: ConstantValue::Number(value),
            },
            span: BytecodeSpan { start: 0, end: 1 },
        };
        let procedure = Procedure {
            id: 20,
            name: "try".into(),
            argument_count: 0,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![
                BasicBlock {
                    id: BlockId(0),
                    bytecode_offset: 0,
                    parameters: vec![],
                    instructions: vec![constant(0, 1.0)],
                    terminator: Terminator::Return { value: ValueId(0) },
                    exception: Some(ExceptionEdge {
                        target: BlockId(1),
                        arguments: vec![],
                        exception_local: None,
                    }),
                },
                BasicBlock {
                    id: BlockId(1),
                    bytecode_offset: 1,
                    parameters: vec![],
                    instructions: vec![constant(1, 0.0)],
                    terminator: Terminator::Return { value: ValueId(1) },
                    exception: None,
                },
            ],
        };
        let (module, stats) = optimize_module(&Module {
            procedures: vec![procedure],
            ..Default::default()
        });
        assert_eq!(stats.unreachable_blocks_removed, 0);
        assert_eq!(module.procedures[0].blocks.len(), 2);
        crate::mir::verify_module(&module).unwrap();
    }

    #[test]
    fn removes_dead_pure_chains_but_retains_throwing_arithmetic() {
        let instruction = |id, operation| Instruction {
            result: Some(ValueId(id)),
            result_type: Some(ValueType::Number),
            operation,
            span: BytecodeSpan { start: 0, end: 1 },
        };
        let procedure = Procedure {
            id: 21,
            name: "dead_values".into(),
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
                exception: None,
                instructions: vec![
                    instruction(
                        0,
                        Operation::Load {
                            place: Place::Argument(0),
                        },
                    ),
                    instruction(
                        1,
                        Operation::Unary {
                            operation: UnaryOperation::Negate,
                            value: ValueId(0),
                        },
                    ),
                    instruction(
                        2,
                        Operation::Binary {
                            operation: BinaryOperation::Divide,
                            lhs: ValueId(0),
                            rhs: ValueId(0),
                        },
                    ),
                    instruction(
                        3,
                        Operation::Constant {
                            value: ConstantValue::Null,
                        },
                    ),
                ],
                terminator: Terminator::Return { value: ValueId(3) },
            }],
        };
        let (module, stats) = optimize_module(&Module {
            procedures: vec![procedure],
            ..Default::default()
        });
        assert_eq!(stats.dead_values_simplified, 1);
        let operations: Vec<_> = module.procedures[0].blocks[0]
            .instructions
            .iter()
            .map(|instruction| &instruction.operation)
            .collect();
        assert_eq!(
            operations.len(),
            4,
            "fuel-visible instruction count changed"
        );
        assert!(!operations
            .iter()
            .any(|operation| matches!(operation, Operation::Unary { .. })));
        assert!(operations.iter().any(|operation| matches!(
            operation,
            Operation::Binary {
                operation: BinaryOperation::Divide,
                ..
            }
        )));
        crate::mir::verify_module(&module).unwrap();
    }

    #[test]
    fn removes_a_long_dead_chain_in_one_liveness_walk() {
        let span = BytecodeSpan { start: 0, end: 1 };
        let mut instructions = vec![Instruction {
            result: Some(ValueId(0)),
            result_type: Some(ValueType::Number),
            operation: Operation::Load {
                place: Place::Argument(0),
            },
            span,
        }];
        for value in 1..=128 {
            instructions.push(Instruction {
                result: Some(ValueId(value)),
                result_type: Some(ValueType::Number),
                operation: Operation::Unary {
                    operation: UnaryOperation::Negate,
                    value: ValueId(value - 1),
                },
                span,
            });
        }
        instructions.push(Instruction {
            result: Some(ValueId(129)),
            result_type: Some(ValueType::Null),
            operation: Operation::Constant {
                value: ConstantValue::Null,
            },
            span,
        });
        let procedure = Procedure {
            id: 22,
            name: "long_dead_chain".into(),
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
                exception: None,
                instructions,
                terminator: Terminator::Return {
                    value: ValueId(129),
                },
            }],
        };
        let (module, stats) = optimize_module(&Module {
            procedures: vec![procedure],
            ..Default::default()
        });
        assert_eq!(stats.dead_values_simplified, 129);
        assert_eq!(
            module.procedures[0].blocks[0].instructions.len(),
            130,
            "fuel-visible instruction count changed"
        );
        assert!(module.procedures[0].blocks[0].instructions[..129]
            .iter()
            .all(|instruction| matches!(
                instruction.operation,
                Operation::Constant {
                    value: ConstantValue::Null
                }
            )));
        crate::mir::verify_module(&module).unwrap();
    }
}
