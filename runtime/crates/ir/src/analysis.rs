//! Conservative whole-module facts used by optimization and native lowering.
//!
//! The analysis deliberately prefers false negatives: a procedure is only
//! native-eligible when every observable effect and suspension edge is known.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use crate::mir::{
    BlockId, CallTarget, Module, Operation, Procedure, Terminator, ValueId, ValueType,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcedureEffects {
    pub reads_world: bool,
    pub writes_world: bool,
    pub allocates: bool,
    pub calls_dynamic: bool,
    pub may_throw: bool,
    pub may_suspend: bool,
    pub spawns: bool,
}

impl ProcedureEffects {
    fn merge(&mut self, other: Self) -> bool {
        let before = *self;
        self.reads_world |= other.reads_world;
        self.writes_world |= other.writes_world;
        self.allocates |= other.allocates;
        self.calls_dynamic |= other.calls_dynamic;
        self.may_throw |= other.may_throw;
        self.may_suspend |= other.may_suspend;
        self.spawns |= other.spawns;
        *self != before
    }

    pub fn pure_non_suspending(self) -> bool {
        !self.reads_world
            && !self.writes_world
            && !self.allocates
            && !self.calls_dynamic
            && !self.may_throw
            && !self.may_suspend
            && !self.spawns
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SafepointKind {
    Call,
    OpaqueRuntime,
    LoopBackedge,
    Spawn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Safepoint {
    pub block: BlockId,
    /// `Some(i)` identifies an instruction; `None` identifies the terminator.
    pub instruction: Option<usize>,
    pub kind: SafepointKind,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcedureAnalysis {
    pub effects: ProcedureEffects,
    pub safepoints: Vec<Safepoint>,
    pub value_types: BTreeMap<ValueId, ValueType>,
    /// SSA values live after each safepoint. A suspending instruction's own
    /// result is deliberately absent: it is supplied by the resume event.
    pub live_at_safepoints: BTreeMap<(BlockId, Option<usize>), BTreeSet<ValueId>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleAnalysis {
    pub procedures: BTreeMap<u32, ProcedureAnalysis>,
}

pub fn analyze_module(module: &Module) -> ModuleAnalysis {
    let mut analyses = BTreeMap::new();
    let mut direct_calls = BTreeMap::<u32, BTreeSet<u32>>::new();
    for procedure in &module.procedures {
        let (mut analysis, calls) = analyze_procedure(procedure);
        // OpenDream represents host builtins as synthetic null-return bodies.
        // Their real suspension behavior is therefore not visible in their
        // MIR, but it must participate in transitive call-effect propagation.
        if matches!(procedure.name.as_str(), "sleep" | "input") {
            analysis.effects.may_suspend = true;
        }
        analyses.insert(procedure.id, analysis);
        direct_calls.insert(procedure.id, calls);
    }

    // Suspension/effect facts flow transitively through statically resolved
    // calls. The finite bit lattice converges quickly even for recursive DM.
    loop {
        let snapshot: BTreeMap<_, _> = analyses
            .iter()
            .map(|(id, analysis)| (*id, analysis.effects))
            .collect();
        let mut changed = false;
        for (caller, callees) in &direct_calls {
            let analysis = analyses.get_mut(caller).expect("caller was analyzed");
            for callee in callees {
                if let Some(effects) = snapshot.get(callee) {
                    changed |= analysis.effects.merge(*effects);
                } else {
                    changed |= analysis.effects.merge(ProcedureEffects {
                        calls_dynamic: true,
                        may_throw: true,
                        may_suspend: true,
                        ..Default::default()
                    });
                }
            }
        }
        if !changed {
            break;
        }
    }
    for procedure in &module.procedures {
        let analysis = analyses
            .get_mut(&procedure.id)
            .expect("every procedure was analyzed");
        analysis.live_at_safepoints = safepoint_liveness(procedure, &analysis.safepoints);
    }
    ModuleAnalysis {
        procedures: analyses,
    }
}

fn safepoint_liveness(
    procedure: &Procedure,
    safepoints: &[Safepoint],
) -> BTreeMap<(BlockId, Option<usize>), BTreeSet<ValueId>> {
    let blocks = procedure
        .blocks
        .iter()
        .map(|block| (block.id, block))
        .collect::<BTreeMap<_, _>>();
    let mut live_in = procedure
        .blocks
        .iter()
        .map(|block| (block.id, BTreeSet::new()))
        .collect::<BTreeMap<_, _>>();
    let mut live_after = BTreeMap::new();
    loop {
        let before = live_in.clone();
        live_after.clear();
        for block in procedure.blocks.iter().rev() {
            let mut live = BTreeSet::new();
            for (target, arguments) in successor_edges(&block.terminator) {
                let Some(target_block) = blocks.get(&target) else {
                    continue;
                };
                for value in &live_in[&target] {
                    if let Some(parameter) = target_block
                        .parameters
                        .iter()
                        .position(|parameter| parameter.value == *value)
                    {
                        if let Some(argument) = arguments.get(parameter) {
                            live.insert(*argument);
                        }
                    } else {
                        live.insert(*value);
                    }
                }
            }
            live.extend(block.terminator.values());
            if let Some(exception) = &block.exception {
                live.extend(exception.arguments.iter().copied());
            }
            live_after.insert((block.id, None), live.clone());
            for (index, instruction) in block.instructions.iter().enumerate().rev() {
                let mut captured = live.clone();
                if let Some(result) = instruction.result {
                    captured.remove(&result);
                    live.remove(&result);
                }
                live_after.insert((block.id, Some(index)), captured);
                live.extend(instruction.operation.values());
            }
            live_in.insert(block.id, live);
        }
        if live_in == before {
            break;
        }
    }
    safepoints
        .iter()
        .map(|safepoint| {
            let key = (safepoint.block, safepoint.instruction);
            (key, live_after.get(&key).cloned().unwrap_or_default())
        })
        .collect()
}

fn analyze_procedure(procedure: &Procedure) -> (ProcedureAnalysis, BTreeSet<u32>) {
    let mut analysis = ProcedureAnalysis::default();
    let mut direct_calls = BTreeSet::new();
    let cyclic_edges = cyclic_edges(procedure);

    for block in &procedure.blocks {
        for parameter in &block.parameters {
            analysis
                .value_types
                .insert(parameter.value, parameter.ty.clone());
        }
        for (index, instruction) in block.instructions.iter().enumerate() {
            if let (Some(result), Some(ty)) = (instruction.result, instruction.result_type.as_ref())
            {
                analysis.value_types.insert(result, ty.clone());
            }
            match &instruction.operation {
                Operation::Constant { value } => {
                    if let Some(result) = instruction.result {
                        analysis.value_types.insert(result, constant_type(value));
                    }
                }
                Operation::Load { place } => {
                    use crate::mir::Place;
                    match place {
                        Place::Global(_) | Place::Field { .. } | Place::Index { .. } => {
                            analysis.effects.reads_world = true;
                        }
                        _ => {}
                    }
                }
                Operation::Store { place, .. } => {
                    use crate::mir::Place;
                    if matches!(
                        place,
                        Place::Global(_) | Place::Field { .. } | Place::Index { .. }
                    ) {
                        analysis.effects.writes_world = true;
                    }
                }
                Operation::Binary {
                    operation:
                        crate::mir::BinaryOperation::Divide | crate::mir::BinaryOperation::Modulus,
                    ..
                } => analysis.effects.may_throw = true,
                Operation::CreateList { .. } => analysis.effects.allocates = true,
                Operation::Call { target, .. } => {
                    analysis.safepoints.push(Safepoint {
                        block: block.id,
                        instruction: Some(index),
                        kind: SafepointKind::Call,
                    });
                    match target {
                        CallTarget::Global(id) => {
                            direct_calls.insert(*id);
                        }
                        CallTarget::External { .. } => {
                            analysis.effects.reads_world = true;
                            analysis.effects.writes_world = true;
                            analysis.effects.may_throw = true;
                            analysis.effects.may_suspend = true;
                        }
                        _ => {
                            analysis.effects.calls_dynamic = true;
                            analysis.effects.may_throw = true;
                            analysis.effects.may_suspend = true;
                        }
                    }
                }
                Operation::OpenDream { opcode, .. } => {
                    analysis.safepoints.push(Safepoint {
                        block: block.id,
                        instruction: Some(index),
                        kind: SafepointKind::OpaqueRuntime,
                    });
                    analysis.effects.reads_world = true;
                    analysis.effects.writes_world = true;
                    analysis.effects.may_throw = true;
                    // Input/prompt is known to suspend; all other opaque
                    // operations remain non-native-eligible through effects.
                    analysis.effects.may_suspend |= *opcode == 0x45;
                }
                Operation::PeekReference { .. } => analysis.effects.reads_world = true,
                _ => {}
            }
        }

        if block.exception.is_some() {
            analysis.effects.may_throw = true;
        }
        if matches!(block.terminator, Terminator::Throw { .. }) {
            analysis.effects.may_throw = true;
        }
        if matches!(block.terminator, Terminator::Spawn { .. }) {
            analysis.effects.spawns = true;
            analysis.effects.may_suspend = true;
            analysis.safepoints.push(Safepoint {
                block: block.id,
                instruction: None,
                kind: SafepointKind::Spawn,
            });
        }
        for target in successor_blocks(&block.terminator) {
            if cyclic_edges.contains(&(block.id, target)) {
                analysis.safepoints.push(Safepoint {
                    block: block.id,
                    instruction: None,
                    kind: SafepointKind::LoopBackedge,
                });
                break;
            }
        }
    }
    analysis.safepoints.sort();
    analysis.safepoints.dedup();
    (analysis, direct_calls)
}

/// Returns every CFG edge that participates in a cycle. Unlike bytecode
/// offset based backedge detection this also handles reordered and
/// irreducible control flow.
fn cyclic_edges(procedure: &Procedure) -> BTreeSet<(BlockId, BlockId)> {
    let successors: BTreeMap<_, _> = procedure
        .blocks
        .iter()
        .map(|block| (block.id, successor_blocks(&block.terminator)))
        .collect();
    let mut result = BTreeSet::new();
    for (source, targets) in &successors {
        for target in targets {
            let mut pending = vec![*target];
            let mut visited = BTreeSet::new();
            while let Some(current) = pending.pop() {
                if current == *source {
                    result.insert((*source, *target));
                    break;
                }
                if visited.insert(current) {
                    pending.extend(successors.get(&current).into_iter().flatten().copied());
                }
            }
        }
    }
    result
}

/// Validates that every possible CFG cycle crosses a terminator safepoint.
/// Native tiers may rely on this guarantee when inserting fuel checks.
pub fn verify_safepoints(
    procedure: &Procedure,
    analysis: &ProcedureAnalysis,
) -> Result<(), (BlockId, BlockId)> {
    let protected: BTreeSet<_> = analysis
        .safepoints
        .iter()
        .filter(|point| point.instruction.is_none() && point.kind == SafepointKind::LoopBackedge)
        .map(|point| point.block)
        .collect();
    cyclic_edges(procedure)
        .into_iter()
        .find(|(source, _)| !protected.contains(source))
        .map_or(Ok(()), Err)
}

fn constant_type(value: &crate::mir::ConstantValue) -> ValueType {
    use crate::mir::ConstantValue;
    match value {
        ConstantValue::Null => ValueType::Null,
        ConstantValue::Number(_) => ValueType::Number,
        ConstantValue::String(_) => ValueType::String,
        ConstantValue::Type(_) => ValueType::Type,
        ConstantValue::Resource(_) => ValueType::Resource,
        ConstantValue::Procedure(_) => ValueType::Procedure,
    }
}

fn successor_edges(terminator: &Terminator) -> Vec<(BlockId, &[ValueId])> {
    match terminator {
        Terminator::Jump { target, arguments } => vec![(*target, arguments)],
        Terminator::Branch {
            when_true,
            true_arguments,
            when_false,
            false_arguments,
            ..
        } => vec![(*when_true, true_arguments), (*when_false, false_arguments)],
        Terminator::OpenDreamBranch {
            fallthrough,
            fallthrough_arguments,
            target,
            target_arguments,
            ..
        } => vec![
            (*fallthrough, fallthrough_arguments),
            (*target, target_arguments),
        ],
        Terminator::Spawn {
            body,
            body_arguments,
            continuation,
            continuation_arguments,
            ..
        } => vec![
            (*body, body_arguments),
            (*continuation, continuation_arguments),
        ],
        Terminator::Return { .. } | Terminator::Unreachable | Terminator::Throw { .. } => vec![],
    }
}

fn successor_blocks(terminator: &Terminator) -> Vec<BlockId> {
    match terminator {
        Terminator::Jump { target, .. } => vec![*target],
        Terminator::Branch {
            when_true,
            when_false,
            ..
        } => vec![*when_true, *when_false],
        Terminator::OpenDreamBranch {
            fallthrough,
            target,
            ..
        } => vec![*fallthrough, *target],
        Terminator::Spawn {
            body, continuation, ..
        } => vec![*body, *continuation],
        Terminator::Return { .. } | Terminator::Unreachable | Terminator::Throw { .. } => vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mir::*;

    fn instruction(result: u32, operation: Operation) -> Instruction {
        Instruction {
            result: Some(ValueId(result)),
            result_type: Some(ValueType::Dynamic),
            operation,
            span: BytecodeSpan { start: 0, end: 1 },
        }
    }

    #[test]
    fn effects_propagate_and_loop_backedges_are_safepoints() {
        let leaf = Procedure {
            id: 1,
            name: "leaf".into(),
            argument_count: 0,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                instructions: vec![instruction(
                    0,
                    Operation::OpenDream {
                        opcode: 0x45,
                        operands: vec![],
                        inputs: vec![],
                        output_count: 1,
                    },
                )],
                terminator: Terminator::Return { value: ValueId(0) },
                exception: None,
            }],
        };
        let caller = Procedure {
            id: 0,
            name: "caller".into(),
            argument_count: 0,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                instructions: vec![instruction(
                    0,
                    Operation::Call {
                        target: CallTarget::Global(1),
                        arguments: CallArguments::None,
                    },
                )],
                terminator: Terminator::Jump {
                    target: BlockId(0),
                    arguments: vec![],
                },
                exception: None,
            }],
        };
        let analysis = analyze_module(&Module {
            procedures: vec![caller, leaf],
            ..Default::default()
        });
        assert!(analysis.procedures[&0].effects.may_suspend);
        assert!(analysis.procedures[&0]
            .safepoints
            .iter()
            .any(|p| p.kind == SafepointKind::LoopBackedge));
        assert_eq!(
            analysis.procedures[&1].value_types[&ValueId(0)],
            ValueType::Dynamic
        );
        assert!(verify_safepoints(
            &analysis_fixture_procedure(),
            &analyze_module(&Module {
                procedures: vec![analysis_fixture_procedure()],
                ..Default::default()
            })
            .procedures[&0]
        )
        .is_ok());
    }

    fn analysis_fixture_procedure() -> Procedure {
        Procedure {
            id: 0,
            name: "loop".into(),
            argument_count: 0,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 10,
                parameters: vec![],
                instructions: vec![],
                terminator: Terminator::Jump {
                    target: BlockId(0),
                    arguments: vec![],
                },
                exception: None,
            }],
        }
    }

    #[test]
    fn suspension_liveness_excludes_dead_values_and_the_pending_result() {
        let procedure = Procedure {
            id: 0,
            name: "live".into(),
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
                            value: ConstantValue::Number(4.0),
                        },
                    ),
                    instruction(
                        1,
                        Operation::Constant {
                            value: ConstantValue::Number(99.0),
                        },
                    ),
                    instruction(
                        2,
                        Operation::OpenDream {
                            opcode: 0x45,
                            operands: vec![],
                            inputs: vec![],
                            output_count: 1,
                        },
                    ),
                    instruction(
                        3,
                        Operation::Binary {
                            operation: BinaryOperation::Add,
                            lhs: ValueId(0),
                            rhs: ValueId(2),
                        },
                    ),
                ],
                terminator: Terminator::Return { value: ValueId(3) },
                exception: None,
            }],
        };
        let module = Module {
            procedures: vec![procedure],
            ..Default::default()
        };
        let analysis = analyze_module(&module);
        assert_eq!(
            analysis.procedures[&0].live_at_safepoints[&(BlockId(0), Some(2))],
            [ValueId(0)].into_iter().collect()
        );
    }
}
