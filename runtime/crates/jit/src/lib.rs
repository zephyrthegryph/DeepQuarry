//! Conservative Cranelift lowering for verified RustyDream MIR.
//!
//! Native code is an optional tier. A procedure that cannot be proven safe is
//! rejected and remains executable by the verified MIR interpreter.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use cranelift_codegen::{
    ir::{
        AbiParam, InstBuilder, MemFlags, Signature, StackSlotData, StackSlotKind,
        condcodes::{FloatCC, IntCC},
        types,
    },
    settings::{self, Configurable},
};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext, Switch};
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{FuncId, Linkage, Module, default_libcall_names};
use rustydream_ir::{
    analysis::{ProcedureEffects, SafepointKind, analyze_module, verify_safepoints},
    mir::{
        BinaryOperation, BlockId, CallArguments, CallTarget, ConstantValue, Module as MirModule,
        OpenDreamOperand, Operation, Place, Procedure, Terminator, UnaryOperation, ValueId,
        ValueType,
    },
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum JitError {
    #[error("Cranelift module error: {0}")]
    Module(#[from] cranelift_module::ModuleError),
    #[error("Cranelift code generation error: {0}")]
    Codegen(#[from] cranelift_codegen::CodegenError),
    #[error("procedure {procedure} is not eligible for native lowering: {reason}")]
    Ineligible { procedure: u32, reason: String },
}

fn direct_call_candidate(procedure: &Procedure) -> bool {
    procedure.blocks.len() == 1
        && procedure.blocks[0].exception.is_none()
        && matches!(procedure.blocks[0].terminator, Terminator::Return { .. })
        && procedure.blocks[0].instructions.iter().any(|instruction| {
            matches!(
                instruction.operation,
                Operation::Call {
                    target: CallTarget::Global(_),
                    arguments: CallArguments::None | CallArguments::Positional(_)
                }
            )
        })
        && procedure.blocks[0].instructions.iter().all(|instruction| {
            matches!(
                instruction.operation,
                Operation::Constant { .. }
                    | Operation::Load {
                        place: Place::Argument(_)
                    }
                    | Operation::Binary { .. }
                    | Operation::Unary { .. }
                    | Operation::Discard { .. }
                    | Operation::Call {
                        target: CallTarget::Global(_),
                        arguments: CallArguments::None | CallArguments::Positional(_)
                    }
            )
        })
}

fn lazy_atomic_candidate(procedure: &Procedure, effects: ProcedureEffects) -> bool {
    effects.pure_non_suspending()
        && procedure.blocks.len() == 1
        && procedure.blocks[0].exception.is_none()
        && matches!(procedure.blocks[0].terminator, Terminator::Return { .. })
        && procedure.blocks[0].instructions.iter().all(|instruction| {
            instruction.result.is_some()
                && matches!(
                    instruction.operation,
                    Operation::Constant { .. }
                        | Operation::Load {
                            place: Place::Argument(_)
                        }
                        | Operation::Binary {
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
                        }
                )
        })
}

fn ordinary_effectful_candidate(procedure: &Procedure, effects: ProcedureEffects) -> bool {
    !effects.may_suspend
        && !effects.spawns
        && !effects.calls_dynamic
        && procedure
            .blocks
            .iter()
            .all(|block| block.exception.is_none())
        && procedure.blocks.iter().all(|block| {
            matches!(
                block.terminator,
                Terminator::Jump { .. } | Terminator::Branch { .. } | Terminator::Return { .. }
            )
        })
        && procedure
            .blocks
            .iter()
            .flat_map(|block| &block.instructions)
            .all(|instruction| match &instruction.operation {
                Operation::Constant { .. }
                | Operation::Load {
                    place:
                        Place::Argument(_)
                        | Place::Local(_)
                        | Place::Global(_)
                        | Place::Field { .. }
                        | Place::Index { .. },
                }
                | Operation::Store {
                    place:
                        Place::Local(_)
                        | Place::Global(_)
                        | Place::Field { .. }
                        | Place::Index { .. },
                    ..
                }
                | Operation::CreateList { .. }
                | Operation::FormatString { .. }
                | Operation::OpenDream {
                    opcode: 0x36,
                    output_count: 1,
                    ..
                }
                | Operation::TupleElement { index: 0, .. }
                | Operation::Call {
                    target: CallTarget::Global(_),
                    arguments: CallArguments::None | CallArguments::Positional(_),
                } => true,
                Operation::Binary {
                    operation,
                    ..
                } => !matches!(
                    operation,
                    BinaryOperation::Divide | BinaryOperation::Modulus
                ),
                Operation::Unary { .. } => true,
                _ => false,
            })
}

fn has_ordinary_effect(procedure: &Procedure) -> bool {
    procedure
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .any(|instruction| {
            matches!(
                instruction.operation,
                Operation::Load {
                    place: Place::Local(_)
                        | Place::Global(_)
                        | Place::Field { .. }
                        | Place::Index { .. }
                } | Operation::Store {
                    place: Place::Local(_)
                        | Place::Global(_)
                        | Place::Field { .. }
                        | Place::Index { .. },
                    ..
                } | Operation::CreateList { .. }
                    | Operation::FormatString { .. }
                    | Operation::Unary { .. }
                    | Operation::Binary { .. }
                    | Operation::OpenDream { opcode: 0x36, .. }
                    | Operation::Call {
                        target: CallTarget::Global(_),
                        ..
                    }
            )
        })
}

fn direct_scalar_mode() -> &'static str {
    static MODE: OnceLock<String> = OnceLock::new();
    MODE.get_or_init(|| {
        std::env::var("RUSTYDREAM_DIRECT_SCALARS").unwrap_or_else(|_| "safe".into())
    })
}

fn direct_binary_lowering_enabled() -> bool {
    matches!(direct_scalar_mode(), "safe" | "all" | "1" | "binary")
}

fn direct_numeric_unary_lowering_enabled() -> bool {
    matches!(
        direct_scalar_mode(),
        "safe" | "all" | "1" | "unary" | "unary-numeric"
    )
}

fn direct_truth_unary_lowering_enabled() -> bool {
    matches!(
        direct_scalar_mode(),
        "safe" | "all" | "1" | "unary" | "unary-truth"
    )
}

fn direct_equality_lowering_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var("RUSTYDREAM_DIRECT_EQUALITY")
            .map(|value| value != "0")
            .unwrap_or(true)
    })
}

/// OpenDream represents many host-provided builtins as a synthetic null
/// procedure. ECS recognizes that shape and supplies semantics such as sleep,
/// input, and world operations. Native code must never call the placeholder
/// body directly or it would silently bypass suspension and other host effects.
fn semantic_stub_candidate(procedure: &Procedure) -> bool {
    let [block] = procedure.blocks.as_slice() else {
        return procedure
            .blocks
            .iter()
            .all(|block| block.instructions.is_empty());
    };
    let [instruction] = block.instructions.as_slice() else {
        return block.instructions.is_empty();
    };
    matches!(
        (&instruction.operation, &block.terminator),
        (
            Operation::Constant {
                value: ConstantValue::Null
            },
            Terminator::Return { value }
        ) if instruction.result == Some(*value)
            && instruction.span.start == 0
            && instruction.span.end == 0
    )
}

/// Compile an atomic direct caller once every callee is already known atomic.
/// `ReturnKind` is the tag carried by this ABI. Dynamic argument/result shapes
/// are rejected rather than guessed, and aggregate fuel includes nested work.
fn compile_direct_caller(
    module: &mut JITModule,
    procedure: &Procedure,
    function_id: FuncId,
    callees: &BTreeMap<u32, (u16, FuncId, ReturnKind, Option<usize>)>,
) -> Result<Option<(ReturnKind, usize)>, JitError> {
    let block = &procedure.blocks[0];
    let mut context = module.make_context();
    context
        .func
        .signature
        .params
        .push(AbiParam::new(module.target_config().pointer_type()));
    context
        .func
        .signature
        .params
        .push(AbiParam::new(module.target_config().pointer_type()));
    context
        .func
        .signature
        .params
        .push(AbiParam::new(module.target_config().pointer_type()));
    context
        .func
        .signature
        .returns
        .push(AbiParam::new(types::F64));
    let mut builder_context = FunctionBuilderContext::new();
    let mut function = FunctionBuilder::new(&mut context.func, &mut builder_context);
    let entry = function.create_block();
    function.append_block_params_for_function_params(entry);
    function.switch_to_block(entry);
    function.seal_block(entry);
    let base = function.block_params(entry)[0];
    let tag_base = function.block_params(entry)[1];
    let result_tag_ptr = function.block_params(entry)[2];
    let mut values = BTreeMap::new();
    let mut kinds = BTreeMap::new();
    let mut dynamic_tags = BTreeMap::new();
    let mut nested_fuel = 0usize;

    for instruction in &block.instructions {
        let Some(result) = instruction.result else {
            return Ok(None);
        };
        let (value, kind) = match &instruction.operation {
            Operation::Constant { value } => match value {
                ConstantValue::Null => (function.ins().f64const(0.0), ReturnKind::Null),
                ConstantValue::Number(value) => (
                    function.ins().f64const(f64::from(*value)),
                    ReturnKind::Number,
                ),
                ConstantValue::String(value) => (
                    function.ins().f64const(f64::from(*value)),
                    ReturnKind::String,
                ),
                ConstantValue::Type(value) => {
                    (function.ins().f64const(f64::from(*value)), ReturnKind::Type)
                }
                ConstantValue::Resource(value) => (
                    function.ins().f64const(f64::from(*value)),
                    ReturnKind::Resource,
                ),
                ConstantValue::Procedure(value) => (
                    function.ins().f64const(f64::from(*value)),
                    ReturnKind::Procedure,
                ),
            },
            Operation::Load {
                place: Place::Argument(index),
            } if u16::from(*index) < procedure.argument_count => {
                let kind = match instruction.result_type {
                    Some(ValueType::Null) => ReturnKind::Null,
                    Some(ValueType::Number) => ReturnKind::Number,
                    Some(ValueType::String) => ReturnKind::String,
                    Some(ValueType::Type) => ReturnKind::Type,
                    Some(ValueType::Resource) => ReturnKind::Resource,
                    Some(ValueType::Procedure) => ReturnKind::Procedure,
                    _ => {
                        let tag = function.ins().load(
                            types::I8,
                            MemFlags::trusted(),
                            tag_base,
                            i32::from(*index),
                        );
                        dynamic_tags.insert(result, tag);
                        ReturnKind::Number
                    }
                };
                (
                    function.ins().load(
                        types::F64,
                        MemFlags::trusted(),
                        base,
                        i32::from(*index) * 8,
                    ),
                    kind,
                )
            }
            Operation::Binary {
                operation,
                lhs,
                rhs,
            } => {
                let (Some(lhs_value), Some(rhs_value)) =
                    (values.get(lhs).copied(), values.get(rhs).copied())
                else {
                    return Ok(None);
                };
                let (Some(lhs_kind), Some(rhs_kind)) =
                    (kinds.get(lhs).copied(), kinds.get(rhs).copied())
                else {
                    return Ok(None);
                };
                let value = match operation {
                    BinaryOperation::Add
                    | BinaryOperation::Subtract
                    | BinaryOperation::Multiply
                        if matches!(lhs_kind, ReturnKind::Number | ReturnKind::Null)
                            && matches!(rhs_kind, ReturnKind::Number | ReturnKind::Null) =>
                    {
                        match operation {
                            BinaryOperation::Add => function.ins().fadd(lhs_value, rhs_value),
                            BinaryOperation::Subtract => function.ins().fsub(lhs_value, rhs_value),
                            BinaryOperation::Multiply => function.ins().fmul(lhs_value, rhs_value),
                            _ => unreachable!(),
                        }
                    }
                    BinaryOperation::Equal | BinaryOperation::NotEqual
                        if comparable_kinds(lhs_kind, rhs_kind) =>
                    {
                        lower_numeric_comparison(&mut function, *operation, lhs_value, rhs_value)
                    }
                    BinaryOperation::Less
                    | BinaryOperation::LessEqual
                    | BinaryOperation::Greater
                    | BinaryOperation::GreaterEqual
                        if matches!(lhs_kind, ReturnKind::Number | ReturnKind::Null)
                            && matches!(rhs_kind, ReturnKind::Number | ReturnKind::Null) =>
                    {
                        lower_numeric_comparison(&mut function, *operation, lhs_value, rhs_value)
                    }
                    _ => return Ok(None),
                };
                (value, ReturnKind::Number)
            }
            Operation::Unary { operation, value } => {
                let (Some(native), Some(kind)) =
                    (values.get(value).copied(), kinds.get(value).copied())
                else {
                    return Ok(None);
                };
                if *operation == UnaryOperation::IsNull {
                    if let Some(tag) = dynamic_tags.get(value).copied() {
                        let predicate =
                            function
                                .ins()
                                .icmp_imm(IntCC::Equal, tag, i64::from(TAG_NULL));
                        (
                            function.ins().fcvt_from_uint(types::F64, predicate),
                            ReturnKind::Number,
                        )
                    } else {
                        (
                            function.ins().f64const(f64::from(kind == ReturnKind::Null)),
                            ReturnKind::Number,
                        )
                    }
                } else if numeric_unary_supported(*operation)
                    && matches!(kind, ReturnKind::Number | ReturnKind::Null)
                {
                    (
                        lower_numeric_unary(&mut function, *operation, native),
                        ReturnKind::Number,
                    )
                } else {
                    return Ok(None);
                }
            }
            Operation::Discard { value } => {
                let (Some(native), Some(kind)) =
                    (values.get(value).copied(), kinds.get(value).copied())
                else {
                    return Ok(None);
                };
                (native, kind)
            }
            Operation::Call {
                target: CallTarget::Global(callee),
                arguments,
            } => {
                let Some((arity, callee_id, return_kind, Some(callee_fuel))) = callees.get(callee)
                else {
                    return Ok(None);
                };
                let actuals: &[rustydream_ir::mir::ValueId] = match arguments {
                    CallArguments::None => &[],
                    CallArguments::Positional(values) => values,
                    _ => return Ok(None),
                };
                if usize::from(*arity) != actuals.len() {
                    return Ok(None);
                }
                let bytes = u32::try_from(actuals.len().saturating_mul(8)).unwrap_or(u32::MAX);
                let (pointer, tag_pointer) = if bytes == 0 {
                    let null = function
                        .ins()
                        .iconst(module.target_config().pointer_type(), 0);
                    (null, null)
                } else {
                    let slot = function.create_sized_stack_slot(StackSlotData::new(
                        StackSlotKind::ExplicitSlot,
                        bytes,
                        3,
                    ));
                    for (index, id) in actuals.iter().enumerate() {
                        let Some(value) = values.get(id).copied() else {
                            return Ok(None);
                        };
                        function.ins().stack_store(value, slot, (index * 8) as i32);
                    }
                    let tag_slot = function.create_sized_stack_slot(StackSlotData::new(
                        StackSlotKind::ExplicitSlot,
                        u32::try_from(actuals.len()).unwrap_or(u32::MAX),
                        0,
                    ));
                    for (index, id) in actuals.iter().enumerate() {
                        let tag = if let Some(tag) = dynamic_tags.get(id).copied() {
                            tag
                        } else {
                            let Some(kind) = kinds.get(id).copied() else {
                                return Ok(None);
                            };
                            function
                                .ins()
                                .iconst(types::I8, i64::from(return_kind_tag(kind)))
                        };
                        function.ins().stack_store(tag, tag_slot, index as i32);
                    }
                    (
                        function
                            .ins()
                            .stack_addr(module.target_config().pointer_type(), slot, 0),
                        function.ins().stack_addr(
                            module.target_config().pointer_type(),
                            tag_slot,
                            0,
                        ),
                    )
                };
                let result_tag_slot = function.create_sized_stack_slot(StackSlotData::new(
                    StackSlotKind::ExplicitSlot,
                    1,
                    0,
                ));
                let result_tag_pointer = function.ins().stack_addr(
                    module.target_config().pointer_type(),
                    result_tag_slot,
                    0,
                );
                let callee_ref = module.declare_func_in_func(*callee_id, function.func);
                let call = function
                    .ins()
                    .call(callee_ref, &[pointer, tag_pointer, result_tag_pointer]);
                nested_fuel = nested_fuel.saturating_add(*callee_fuel);
                (function.inst_results(call)[0], *return_kind)
            }
            _ => return Ok(None),
        };
        values.insert(result, value);
        kinds.insert(result, kind);
    }
    let Terminator::Return { value } = block.terminator else {
        return Ok(None);
    };
    let (Some(returned), Some(kind)) = (values.get(&value).copied(), kinds.get(&value).copied())
    else {
        return Ok(None);
    };
    let tag = function
        .ins()
        .iconst(types::I8, i64::from(return_kind_tag(kind)));
    function
        .ins()
        .store(MemFlags::trusted(), tag, result_tag_ptr, 0);
    function.ins().return_(&[returned]);
    function.finalize();
    module.define_function(function_id, &mut context)?;
    module.clear_context(&mut context);
    Ok(Some((
        kind,
        block.instructions.len().saturating_add(nested_fuel),
    )))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NativeEligibility {
    pub procedure: u32,
    pub effects: ProcedureEffects,
}

type NumericFn = unsafe extern "C" fn(*const f64, *const u8, *mut u8) -> f64;
type ResumableFn =
    unsafe extern "C" fn(*const f64, *mut u32, *mut f64, *mut u8, *mut usize, *mut f64) -> u32;
type FullResumableFn = unsafe extern "C" fn(
    *const f64,
    *mut u32,
    *mut f64,
    *mut u8,
    *mut usize,
    *mut f64,
    *mut u8,
    *mut usize,
    *mut std::ffi::c_void,
    usize,
    *const FullRuntimeSite,
) -> u32;

#[repr(C)]
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct FullRuntimeSite {
    helper_slot: u32,
    block: u32,
    block_index: u32,
    instruction: u32,
}

impl Default for FullRuntimeSite {
    fn default() -> Self {
        Self {
            helper_slot: u32::MAX,
            block: 0,
            block_index: 0,
            instruction: 0,
        }
    }
}

impl FullRuntimeSite {
    fn position(self) -> Option<FullStatePosition> {
        (self.helper_slot != u32::MAX).then_some(if self.instruction == u32::MAX {
            FullStatePosition::Terminator { block: self.block }
        } else {
            FullStatePosition::Instruction {
                block: self.block,
                instruction: self.instruction as usize,
            }
        })
    }
}

unsafe extern "C" fn full_runtime_site_trampoline(
    _arguments: *const f64,
    state: *mut u32,
    slots: *mut f64,
    tags: *mut u8,
    fuel: *mut usize,
    _result: *mut f64,
    dirty: *mut u8,
    _local_sources: *mut usize,
    runtime_context: *mut std::ffi::c_void,
    runtime_helpers: usize,
    runtime_sites: *const FullRuntimeSite,
) -> u32 {
    if state.is_null() || runtime_helpers == 0 || runtime_sites.is_null() {
        return 4;
    }
    let helpers = runtime_helpers as *const NativeRuntimeHelper;
    loop {
        let site = unsafe { *runtime_sites.add(*state as usize) };
        if site.instruction != u32::MAX && unsafe { *fuel == 0 } {
            return 1;
        }
        let helper = unsafe { *helpers.add(site.helper_slot as usize) };
        let result = unsafe {
            helper(
                runtime_context,
                site.block,
                site.block_index,
                site.instruction,
                slots,
                tags,
                fuel,
                state,
                dirty,
            )
        };
        match result {
            0 => {}
            2 => return 1,
            8 => return 8,
            _ => return 4,
        }
    }
}

/// Narrow runtime-intrinsic entry used by full-native generated code. A zero
/// result means the instruction was completed and its result (if any) was
/// written to the resident payload/tag arrays. Non-zero requests the exact
/// canonical slow path without committing a successor state.
pub type NativeRuntimeHelper = unsafe extern "C" fn(
    *mut std::ffi::c_void,
    u32,
    u32,
    u32,
    *mut f64,
    *mut u8,
    *mut usize,
    *mut u32,
    *mut u8,
) -> u8;
type OrdinaryEffectfulFn = unsafe extern "C" fn(
    *mut std::ffi::c_void,
    *const NativeRuntimeHelper,
    *const f64,
    *const u8,
    *mut f64,
    *mut u8,
    *mut usize,
    u8,
    u32,
    *const f64,
    *const u8,
) -> u8;

struct OrdinaryEffectfulCode {
    arity: u16,
    function: OrdinaryEffectfulFn,
    value_slot_count: usize,
    slot_count: usize,
    local_slot_base: usize,
    local_count: usize,
    argument_slot_base: usize,
    resume_states: BTreeMap<(u32, Option<usize>), u32>,
}

// Full-native generated code selects one runtime entry while the MIR operation
// is still known to the compiler.  The table is deliberately an ABI rather
// than a single `execute(state)` callback: ordinary generated code must never
// redispatch an opcode in the runtime just to discover which primitive it
// intended to call.
pub const NATIVE_HELPER_TERMINATOR: usize = 0;
pub const NATIVE_HELPER_LOAD_LOCAL: usize = 1;
pub const NATIVE_HELPER_STORE_LOCAL: usize = 2;
pub const NATIVE_HELPER_LOAD_GLOBAL: usize = 3;
pub const NATIVE_HELPER_LOAD_INDEX: usize = 4;
pub const NATIVE_HELPER_LOAD_FIELD: usize = 5;
pub const NATIVE_HELPER_STORE_GLOBAL: usize = 6;
pub const NATIVE_HELPER_STORE_INDEX: usize = 7;
pub const NATIVE_HELPER_STORE_FIELD: usize = 8;
pub const NATIVE_HELPER_BINARY: usize = 9;
pub const NATIVE_HELPER_UNARY: usize = 10;
pub const NATIVE_HELPER_CREATE_LIST: usize = 11;
pub const NATIVE_HELPER_TUPLE_ELEMENT: usize = 12;
pub const NATIVE_HELPER_FORMAT_STRING: usize = 13;
pub const NATIVE_HELPER_DISCARD: usize = 14;
pub const NATIVE_HELPER_CALL: usize = 15;
pub const NATIVE_HELPER_PEEK_REFERENCE: usize = 16;
pub const NATIVE_HELPER_CONSTANT: usize = 17;
pub const NATIVE_HELPER_OPEN_DREAM_BASE: usize = 18;
pub const NATIVE_HELPER_DIRECT_LOAD_GLOBAL: usize = NATIVE_HELPER_OPEN_DREAM_BASE + 256;
pub const NATIVE_HELPER_DIRECT_STORE_GLOBAL: usize = NATIVE_HELPER_DIRECT_LOAD_GLOBAL + 1;
pub const NATIVE_HELPER_DIRECT_LOAD_FIELD: usize = NATIVE_HELPER_DIRECT_STORE_GLOBAL + 1;
pub const NATIVE_HELPER_DIRECT_STORE_FIELD: usize = NATIVE_HELPER_DIRECT_LOAD_FIELD + 1;
pub const NATIVE_HELPER_DIRECT_LOAD_INDEX: usize = NATIVE_HELPER_DIRECT_STORE_FIELD + 1;
pub const NATIVE_HELPER_DIRECT_STORE_INDEX: usize = NATIVE_HELPER_DIRECT_LOAD_INDEX + 1;
pub const NATIVE_HELPER_DIRECT_ENUMERATE: usize = NATIVE_HELPER_DIRECT_STORE_INDEX + 1;
pub const NATIVE_HELPER_DIRECT_ENUMERATE_ASSOC: usize = NATIVE_HELPER_DIRECT_ENUMERATE + 1;
pub const NATIVE_HELPER_DIRECT_DEREFERENCE_FIELD: usize = NATIVE_HELPER_DIRECT_ENUMERATE_ASSOC + 1;
pub const NATIVE_HELPER_DIRECT_LIST_CONTAINS: usize = NATIVE_HELPER_DIRECT_DEREFERENCE_FIELD + 1;
pub const NATIVE_HELPER_DIRECT_CREATE_LIST: usize = NATIVE_HELPER_DIRECT_LIST_CONTAINS + 1;
pub const NATIVE_HELPER_DIRECT_LENGTH: usize = NATIVE_HELPER_DIRECT_CREATE_LIST + 1;
pub const NATIVE_HELPER_ORDINARY_CREATE_LIST: usize = NATIVE_HELPER_DIRECT_LENGTH + 1;
pub const NATIVE_HELPER_ORDINARY_BINARY: usize = NATIVE_HELPER_ORDINARY_CREATE_LIST + 1;
pub const NATIVE_HELPER_ORDINARY_UNARY: usize = NATIVE_HELPER_ORDINARY_BINARY + 1;
pub const NATIVE_HELPER_DIRECT_CREATE_OBJECT: usize = NATIVE_HELPER_ORDINARY_UNARY + 1;
pub const NATIVE_HELPER_DIRECT_INITIAL_FIELD: usize = NATIVE_HELPER_DIRECT_CREATE_OBJECT + 1;
pub const NATIVE_HELPER_DIRECT_CREATE_ASSOC_LIST: usize = NATIVE_HELPER_DIRECT_INITIAL_FIELD + 1;
pub const NATIVE_HELPER_DIRECT_STORE_REFERENCE: usize = NATIVE_HELPER_DIRECT_CREATE_ASSOC_LIST + 1;
pub const NATIVE_HELPER_DIRECT_APPEND_REFERENCE: usize = NATIVE_HELPER_DIRECT_STORE_REFERENCE + 1;
pub const NATIVE_HELPER_DIRECT_GLOBAL_VARS: usize = NATIVE_HELPER_DIRECT_APPEND_REFERENCE + 1;
pub const NATIVE_HELPER_DIRECT_PICK: usize = NATIVE_HELPER_DIRECT_GLOBAL_VARS + 1;
pub const NATIVE_HELPER_DIRECT_DEREFERENCE_INDEX: usize = NATIVE_HELPER_DIRECT_PICK + 1;
pub const NATIVE_HELPER_DIRECT_LOAD_LOCAL: usize = NATIVE_HELPER_DIRECT_DEREFERENCE_INDEX + 1;
pub const NATIVE_HELPER_DIRECT_STORE_LOCAL: usize = NATIVE_HELPER_DIRECT_LOAD_LOCAL + 1;
pub const NATIVE_HELPER_ORDINARY_FORMAT_STRING: usize = NATIVE_HELPER_DIRECT_STORE_LOCAL + 1;
pub const NATIVE_HELPER_ORDINARY_CAPTURE_SAFEPOINT: usize =
    NATIVE_HELPER_ORDINARY_FORMAT_STRING + 1;
pub const NATIVE_RUNTIME_HELPER_COUNT: usize = NATIVE_HELPER_ORDINARY_CAPTURE_SAFEPOINT + 1;
/// Marks an ordinary resume position that continues immediately after a
/// completed static call. The scheduler uses the unmarked index to locate the
/// MIR result slot while the generated function uses the marked position as a
/// distinct resume label.
pub const ORDINARY_AFTER_CALL_BIT: usize = 1usize << 31;

fn full_runtime_helper_slot(procedure: &Procedure, position: FullStatePosition) -> usize {
    let FullStatePosition::Instruction { block, instruction } = position else {
        return NATIVE_HELPER_TERMINATOR;
    };
    let operation = &procedure
        .blocks
        .iter()
        .find(|candidate| candidate.id.0 == block)
        .expect("full-native position references a verified block")
        .instructions[instruction]
        .operation;
    match operation {
        Operation::Load {
            place: Place::Local(_),
        } => NATIVE_HELPER_LOAD_LOCAL,
        Operation::Store {
            place: Place::Local(_),
            ..
        } => NATIVE_HELPER_STORE_LOCAL,
        Operation::Load {
            place: Place::Global(_),
        } => NATIVE_HELPER_LOAD_GLOBAL,
        Operation::Load {
            place: Place::Index { .. },
        } => NATIVE_HELPER_LOAD_INDEX,
        Operation::Load {
            place: Place::Field { .. },
        } => NATIVE_HELPER_LOAD_FIELD,
        Operation::Load { .. } => NATIVE_HELPER_LOAD_FIELD,
        Operation::Store {
            place: Place::Global(_),
            ..
        } => NATIVE_HELPER_STORE_GLOBAL,
        Operation::Store {
            place: Place::Index { .. },
            ..
        } => NATIVE_HELPER_STORE_INDEX,
        Operation::Store {
            place: Place::Field { .. },
            ..
        } => NATIVE_HELPER_STORE_FIELD,
        Operation::Store { .. } => NATIVE_HELPER_STORE_FIELD,
        Operation::Binary { .. } => NATIVE_HELPER_BINARY,
        Operation::Unary { .. } => NATIVE_HELPER_UNARY,
        Operation::CreateList { .. } => NATIVE_HELPER_CREATE_LIST,
        Operation::TupleElement { .. } => NATIVE_HELPER_TUPLE_ELEMENT,
        Operation::FormatString { .. } => NATIVE_HELPER_FORMAT_STRING,
        Operation::Discard { .. } => NATIVE_HELPER_DISCARD,
        Operation::Call { .. } => NATIVE_HELPER_CALL,
        Operation::PeekReference { .. } => NATIVE_HELPER_PEEK_REFERENCE,
        Operation::OpenDream { opcode, .. } => NATIVE_HELPER_OPEN_DREAM_BASE + usize::from(*opcode),
        Operation::Constant { .. } => NATIVE_HELPER_CONSTANT,
    }
}

unsafe extern "C" fn dm_numeric_modulus(lhs: f64, rhs: f64) -> f64 {
    lhs % rhs
}

/// Compact shared equality helper for the full dispatcher. Returning 2 means
/// the tagged value needs canonical host semantics; 0/1 are a complete DM
/// equality result. Keeping this logic out of every procedure avoids the code
/// size and relocation blow-up of inlining the full tag decision tree.
unsafe extern "C" fn dm_tagged_equal(lhs: f64, lhs_tag: u8, rhs: f64, rhs_tag: u8) -> u8 {
    if !(TAG_NULL..=TAG_ASSOCIATIVE_LIST).contains(&lhs_tag)
        || !(TAG_NULL..=TAG_ASSOCIATIVE_LIST).contains(&rhs_tag)
    {
        return 2;
    }
    // Ordinary runtime strings are bridge handles, not interned string ids.
    // Their payload bits therefore cannot establish DM content equality. An
    // empty runtime string must also compare canonically with an empty-string
    // constant, which uses the compact TAG_EMPTY_STRING representation.
    if lhs_tag == TAG_STRING || rhs_tag == TAG_STRING {
        return 2;
    }
    if lhs_tag == TAG_EMPTY_STRING && rhs_tag == TAG_EMPTY_STRING {
        return 1;
    }
    if lhs_tag != rhs_tag {
        return 0;
    }
    if lhs_tag == TAG_NUMBER {
        u8::from(lhs == rhs)
    } else {
        u8::from(lhs.to_bits() == rhs.to_bits())
    }
}

/// Return 0/1 for false/true and 2 when canonical host truthiness is needed.
unsafe extern "C" fn dm_tagged_truthy(payload: f64, tag: u8) -> u8 {
    match tag {
        TAG_NULL | TAG_EMPTY_STRING => 0,
        TAG_NUMBER => u8::from(payload != 0.0),
        TAG_STRING | TAG_TYPE | TAG_RESOURCE | TAG_PROCEDURE | TAG_ENTITY | TAG_LIST
        | TAG_ASSOCIATIVE_LIST => 1,
        _ => 2,
    }
}

struct ResumableCode {
    arity: u16,
    function: ResumableFn,
    slot_count: usize,
    entry_state: u32,
    return_kind: ReturnKind,
    deopt_instruction: Option<usize>,
    host_request_instruction: Option<usize>,
    guard_deopt_instruction: Option<usize>,
    guard_valid_spills: Vec<usize>,
    fuel_cost: usize,
    valid_spills_by_state: BTreeMap<u32, Vec<usize>>,
    required_spills: Vec<usize>,
    required_tag_spills: Vec<usize>,
    required_arguments: Vec<usize>,
    required_frame_spills: Vec<usize>,
    required_locals: Vec<usize>,
    argument_tag_base: Option<usize>,
    local_slot_base: Option<usize>,
    local_count: u16,
    written_locals: Vec<usize>,
}

struct PendingResumableCode {
    function_id: FuncId,
    arity: u16,
    slot_count: usize,
    entry_state: u32,
    return_kind: ReturnKind,
    deopt_instruction: Option<usize>,
    host_request_instruction: Option<usize>,
    guard_deopt_instruction: Option<usize>,
    guard_valid_spills: Vec<usize>,
    fuel_cost: usize,
    valid_spills_by_state: BTreeMap<u32, Vec<usize>>,
    required_spills: Vec<usize>,
    required_tag_spills: Vec<usize>,
    required_arguments: Vec<usize>,
    argument_tag_base: Option<usize>,
    local_slot_base: Option<usize>,
    local_count: u16,
    written_locals: Vec<usize>,
}

/// A complete procedure-shaped native dispatcher.  Unlike `ResumableCode`,
/// which represents a profitable pure interval, this code exists for every
/// verified MIR procedure and owns the opaque state used at every semantic
/// boundary.  The first implementation deliberately routes every state
/// through the canonical host operation; direct lowering can replace
/// individual states without changing the continuation ABI.
struct FullResumableCode {
    arity: u16,
    function: FullResumableFn,
    runtime_sites: Vec<FullRuntimeSite>,
    block_entry_states: BTreeMap<u32, u32>,
    entry_state: u32,
    instruction_results: Vec<Option<usize>>,
    sequential_successors: Vec<Option<u32>>,
    direct_results: BTreeMap<u32, usize>,
    direct_returns: BTreeMap<u32, usize>,
    edge_transfers: BTreeMap<(u32, u32), Vec<(usize, usize)>>,
    resolved_enumerators: BTreeMap<u32, ResolvedEnumeratorSite>,
    resolved_dereferences: BTreeMap<u32, ResolvedDereferenceSite>,
    resolved_create_lists: BTreeMap<u32, ResolvedCreateListSite>,
    resolved_create_objects: BTreeMap<u32, ResolvedCreateObjectSite>,
    resolved_initial_fields: BTreeMap<u32, ResolvedInitialFieldSite>,
    resolved_associative_lists: BTreeMap<u32, ResolvedCreateListSite>,
    resolved_reference_stores: BTreeMap<u32, ResolvedReferenceStoreSite>,
    resolved_reference_appends: BTreeMap<u32, ResolvedReferenceStoreSite>,
    resolved_global_vars: BTreeMap<u32, usize>,
    resolved_picks: BTreeMap<u32, ResolvedCreateListSite>,
    resolved_index_dereferences: BTreeMap<u32, ResolvedCreateListSite>,
    resolved_local_loads: BTreeMap<u32, (usize, usize)>,
    resolved_local_stores: BTreeMap<u32, (usize, usize)>,
    direct_argument_sources: BTreeMap<usize, usize>,
    direct_return_value_sources: BTreeSet<(u32, usize)>,
    direct_local_stores: BTreeMap<u32, (usize, usize)>,
    direct_local_sources: BTreeMap<usize, usize>,
    /// The compact set of slots which a directly lowered trace can change.
    /// These are compared only once when the trace reaches a semantic host
    /// boundary, instead of returning to Rust after every direct state.
    direct_spills: Vec<usize>,
    direct_locals: Vec<usize>,
    resident_root_slots: Vec<usize>,
    safepoint_states: BTreeSet<u32>,
    host_requests: Vec<Option<NativeHostRequest>>,
    direct_slot_count: usize,
    argument_tag_base: usize,
    local_slot_base: usize,
    return_value_slot: usize,
    local_count: usize,
    direct_state_count: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct PendingFullResumableCode {
    #[serde(skip)]
    function_id: Option<FuncId>,
    runtime_sites: Vec<FullRuntimeSite>,
    block_entry_states: BTreeMap<u32, u32>,
    arity: u16,
    entry_state: u32,
    instruction_results: BTreeMap<u32, Option<usize>>,
    sequential_successors: BTreeMap<u32, u32>,
    direct_results: BTreeMap<u32, usize>,
    direct_returns: BTreeMap<u32, usize>,
    edge_transfers: BTreeMap<(u32, u32), Vec<(usize, usize)>>,
    resolved_enumerators: BTreeMap<u32, ResolvedEnumeratorSite>,
    resolved_dereferences: BTreeMap<u32, ResolvedDereferenceSite>,
    resolved_create_lists: BTreeMap<u32, ResolvedCreateListSite>,
    resolved_create_objects: BTreeMap<u32, ResolvedCreateObjectSite>,
    resolved_initial_fields: BTreeMap<u32, ResolvedInitialFieldSite>,
    resolved_associative_lists: BTreeMap<u32, ResolvedCreateListSite>,
    resolved_reference_stores: BTreeMap<u32, ResolvedReferenceStoreSite>,
    resolved_reference_appends: BTreeMap<u32, ResolvedReferenceStoreSite>,
    resolved_global_vars: BTreeMap<u32, usize>,
    resolved_picks: BTreeMap<u32, ResolvedCreateListSite>,
    resolved_index_dereferences: BTreeMap<u32, ResolvedCreateListSite>,
    resolved_local_loads: BTreeMap<u32, (usize, usize)>,
    resolved_local_stores: BTreeMap<u32, (usize, usize)>,
    direct_argument_sources: BTreeMap<usize, usize>,
    direct_return_value_sources: BTreeSet<(u32, usize)>,
    direct_local_stores: BTreeMap<u32, (usize, usize)>,
    direct_local_sources: BTreeMap<usize, usize>,
    direct_spills: Vec<usize>,
    direct_locals: Vec<usize>,
    resident_root_slots: Vec<usize>,
    safepoint_states: BTreeSet<u32>,
    host_requests: BTreeMap<u32, NativeHostRequest>,
    direct_slot_count: usize,
    argument_tag_base: usize,
    local_slot_base: usize,
    return_value_slot: usize,
    local_count: usize,
    direct_state_count: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ResolvedEnumeratorSite {
    enumerator: u32,
    destinations: Vec<(u8, Option<u32>)>,
    fallthrough: u32,
    target: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ResolvedDereferenceSite {
    kind: u8,
    payload: Option<u32>,
    name: u32,
    inputs: Vec<usize>,
    result: usize,
    block: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ResolvedCreateListSite {
    inputs: Vec<usize>,
    result: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ResolvedCreateObjectSite {
    inputs: Vec<usize>,
    result: usize,
    argument_type: u8,
    output_count: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ResolvedInitialFieldSite {
    owner: Option<usize>,
    name: Option<usize>,
    result: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ResolvedReferenceStoreSite {
    kind: u8,
    payload: Option<u32>,
    inputs: Vec<usize>,
}

fn full_runtime_position(code: &FullResumableCode, state: u32) -> Option<FullStatePosition> {
    code.runtime_sites
        .get(state as usize)
        .copied()
        .and_then(FullRuntimeSite::position)
}

fn snapshot_resident_roots(
    continuation: &mut NativeContinuation,
    code: &FullResumableCode,
    slots: &[f64],
    tags: &[u8],
) {
    continuation.resident_roots.clear();
    continuation.resident_roots.extend(
        code.resident_root_slots
            .iter()
            .filter_map(|&slot| native_from_parts(slots[slot], tags[slot]))
            .filter(|value| {
                matches!(
                    value,
                    NativeValue::List(_) | NativeValue::AssociativeList(_) | NativeValue::Opaque(_)
                )
            }),
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
enum FullStatePosition {
    Instruction { block: u32, instruction: usize },
    Terminator { block: u32 },
}

/// Assign a dense, stable dispatch state to every executable MIR position.
/// State zero is reserved for invalid/uninitialized continuations, allowing
/// native entry and corrupted-state checks to fail closed.
fn full_state_layout(procedure: &Procedure) -> BTreeMap<FullStatePosition, u32> {
    let mut states = BTreeMap::new();
    let mut next = 1u32;
    for block in &procedure.blocks {
        for instruction in 0..block.instructions.len() {
            states.insert(
                FullStatePosition::Instruction {
                    block: block.id.0,
                    instruction,
                },
                next,
            );
            next = next.checked_add(1).expect("native state id overflow");
        }
        states.insert(FullStatePosition::Terminator { block: block.id.0 }, next);
        next = next.checked_add(1).expect("native state id overflow");
    }
    states
}

/// Result of polling a compiled MIR procedure. Native code is never allowed
/// to hide suspension or run past a scheduler quantum.
#[derive(Clone, Debug, PartialEq)]
pub enum NativePoll {
    Complete(NativeValue),
    /// Complete the procedure with DM's canonical implicit return (`.`)
    /// register. ECS owns values such as tuples and lists which cannot be
    /// reconstructed from a non-owning native tag alone.
    CompleteImplicitReturn,
    Yielded(NativeContinuation),
    Deoptimized(NativeContinuation),
    /// Native code reached an effectful MIR operation. The VM must execute
    /// that operation with its canonical semantic implementation, outside of
    /// the native call, and may then enter another native interval.
    HostRequest(NativeContinuation),
    NotCompiled,
}

/// VM-owned state required to resume native execution or reconstruct MIR at
/// an exact deoptimization boundary. Sparse spills distinguish undefined SSA
/// slots from valid DM numeric zeroes.
#[derive(Clone, Debug, PartialEq)]
pub struct NativeContinuation {
    pub procedure: u32,
    /// Lossless argument values used by tagged native entry and resume.  The
    /// legacy numeric payload vector remains populated for compatibility with
    /// numeric callers.
    pub tagged_arguments: Vec<NativeValue>,
    pub arguments: Vec<f64>,
    pub block: Option<u32>,
    pub instruction: usize,
    /// Opaque Cranelift dispatch state. MIR block ids remain separately
    /// available for verification, diagnostics, and interpreter fallback.
    pub native_state: Option<u32>,
    /// Exact semantic operation requested by a fully lowered native state
    /// machine. This is distinct from the resume position: the host executes
    /// this MIR instruction canonically, writes its result into the frame,
    /// then resumes native control at the following state.
    pub host_request: Option<NativeHostRequest>,
    pub spills: Vec<Option<NativeValue>>,
    pub locals: Vec<Option<NativeValue>>,
    /// Reused full-dispatcher payload/tag storage. Keeping these buffers on
    /// the continuation avoids allocating and reconstructing the whole SSA
    /// slot space at every semantic host boundary.
    pub native_slots: Vec<f64>,
    pub native_tags: Vec<u8>,
    /// Per-slot write markers set directly by a batched Cranelift trace.
    /// Unlike value comparison, these retain an equal-valued write across a
    /// loop back-edge after ECS has cleared the prior block's SSA values.
    pub native_dirty: Vec<u8>,
    /// SSA source id for the most recent direct write to each local. This is
    /// parallel to the procedure-local array, and lets ECS recover canonical
    /// list/opaque values after long scheduler suspensions.
    pub native_local_sources: Vec<usize>,
    /// SSA slots changed by direct native execution since the last host
    /// boundary. The ECS driver drains this sparse list instead of scanning
    /// the procedure's complete spill space after every runtime helper.
    pub dirty_spills: Vec<usize>,
    pub dirty_locals: Vec<(usize, usize)>,
    /// Identity-bearing values held only by dense generated slots. This is a
    /// sparse GC root snapshot; it never participates in semantic replay.
    pub resident_roots: Vec<NativeValue>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NativeHostRequest {
    pub block: u32,
    pub instruction: usize,
    /// When set, `instruction` is ignored and the canonical MIR terminator
    /// for `block` must be serviced before resuming native control.
    pub terminator: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NativeValue {
    Null,
    Number(f64),
    String(u32),
    Type(u32),
    Resource(u32),
    Procedure(u32),
    /// Opaque Bevy entity identity. The payload is carried bit-for-bit through
    /// the existing F64 slot ABI and must never participate in numeric ops.
    Entity(u64),
    /// Opaque DM list identity. List contents remain owned by the VM.
    List(u64),
    AssociativeList(u64),
    /// VM-owned value which has no directly executable native representation
    /// (tuples, output targets, savefiles, and future semantic values). Native
    /// code may transport the identity but must exit to the host to inspect it.
    Opaque(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReturnKind {
    Null,
    Number,
    String,
    Type,
    Resource,
    Procedure,
}

fn return_kind_tag(kind: ReturnKind) -> u8 {
    match kind {
        ReturnKind::Null => TAG_NULL,
        ReturnKind::Number => TAG_NUMBER,
        ReturnKind::String => TAG_STRING,
        ReturnKind::Type => TAG_TYPE,
        ReturnKind::Resource => TAG_RESOURCE,
        ReturnKind::Procedure => TAG_PROCEDURE,
    }
}

const TAG_UNDEFINED: u8 = 0;
const TAG_NULL: u8 = 1;
const TAG_NUMBER: u8 = 2;
const TAG_STRING: u8 = 3;
const TAG_TYPE: u8 = 4;
const TAG_RESOURCE: u8 = 5;
const TAG_PROCEDURE: u8 = 6;
const TAG_EMPTY_STRING: u8 = 7;
const TAG_ENTITY: u8 = 8;
const TAG_LIST: u8 = 9;
const TAG_ASSOCIATIVE_LIST: u8 = 10;
const TAG_OPAQUE: u8 = 11;
/// Internal-only marker for OpenDream's one-output tuple around a direct read
/// of DM's implicit return register. It is consumed by an immediately
/// following TupleElement(0) and must never cross a semantic host boundary.
const TAG_RETURN_VALUE_TUPLE: u8 = 12;

fn native_parts(value: NativeValue) -> (f64, u8) {
    match value {
        NativeValue::Null => (0.0, TAG_NULL),
        NativeValue::Number(value) => (value, TAG_NUMBER),
        NativeValue::String(value) => (f64::from(value), TAG_STRING),
        NativeValue::Type(value) => (f64::from(value), TAG_TYPE),
        NativeValue::Resource(value) => (f64::from(value), TAG_RESOURCE),
        NativeValue::Procedure(value) => (f64::from(value), TAG_PROCEDURE),
        NativeValue::Entity(value) => (f64::from_bits(value), TAG_ENTITY),
        NativeValue::List(value) => (f64::from_bits(value), TAG_LIST),
        NativeValue::AssociativeList(value) => (f64::from_bits(value), TAG_ASSOCIATIVE_LIST),
        NativeValue::Opaque(value) => (f64::from_bits(value), TAG_OPAQUE),
    }
}

fn native_from_parts(payload: f64, tag: u8) -> Option<NativeValue> {
    Some(match tag {
        TAG_NULL => NativeValue::Null,
        TAG_NUMBER => NativeValue::Number(payload),
        TAG_STRING | TAG_EMPTY_STRING => NativeValue::String(payload as u32),
        TAG_TYPE => NativeValue::Type(payload as u32),
        TAG_RESOURCE => NativeValue::Resource(payload as u32),
        TAG_PROCEDURE => NativeValue::Procedure(payload as u32),
        TAG_ENTITY => NativeValue::Entity(payload.to_bits()),
        TAG_LIST => NativeValue::List(payload.to_bits()),
        TAG_ASSOCIATIVE_LIST => NativeValue::AssociativeList(payload.to_bits()),
        TAG_OPAQUE => NativeValue::Opaque(payload.to_bits()),
        _ => return None,
    })
}

pub fn encode_native_value(value: NativeValue) -> (f64, u8) {
    native_parts(value)
}

pub fn decode_native_value(payload: f64, tag: u8) -> Option<NativeValue> {
    native_from_parts(payload, tag)
}

fn comparable_kinds(lhs: ReturnKind, rhs: ReturnKind) -> bool {
    matches!(
        (lhs, rhs),
        (
            ReturnKind::Number | ReturnKind::Null,
            ReturnKind::Number | ReturnKind::Null
        )
    ) || std::mem::discriminant(&lhs) == std::mem::discriminant(&rhs)
}

extern "C" fn dm_unary_math(operation: u32, value: f64) -> f64 {
    // OpenDream/BYOND unary math consumes a single-precision payload even
    // though the VM's general numeric storage is f64.
    let value = value as f32;
    let result = match operation {
        0 => value.to_radians().sin(),
        1 => value.to_radians().cos(),
        2 => value.to_radians().tan(),
        3 => value.asin().to_degrees(),
        4 => value.acos().to_degrees(),
        5 => value.atan().to_degrees(),
        6 => value.ln(),
        _ => unreachable!(),
    };
    f64::from(result)
}

fn lower_numeric_comparison(
    function: &mut FunctionBuilder<'_>,
    operation: BinaryOperation,
    lhs: cranelift_codegen::ir::Value,
    rhs: cranelift_codegen::ir::Value,
) -> cranelift_codegen::ir::Value {
    let code = match operation {
        BinaryOperation::Equal => FloatCC::Equal,
        BinaryOperation::NotEqual => FloatCC::NotEqual,
        BinaryOperation::Less => FloatCC::LessThan,
        BinaryOperation::LessEqual => FloatCC::LessThanOrEqual,
        BinaryOperation::Greater => FloatCC::GreaterThan,
        BinaryOperation::GreaterEqual => FloatCC::GreaterThanOrEqual,
        _ => unreachable!(),
    };
    let condition = function.ins().fcmp(code, lhs, rhs);
    let one = function.ins().f64const(1.0);
    let zero = function.ins().f64const(0.0);
    function.ins().select(condition, one, zero)
}

fn lower_numeric_unary(
    function: &mut FunctionBuilder<'_>,
    operation: UnaryOperation,
    value: cranelift_codegen::ir::Value,
) -> cranelift_codegen::ir::Value {
    if operation == UnaryOperation::BooleanNot {
        let zero = function.ins().f64const(0.0);
        let condition = function.ins().fcmp(FloatCC::Equal, value, zero);
        let one = function.ins().f64const(1.0);
        return function.ins().select(condition, one, zero);
    }
    let narrowed = function.ins().fdemote(types::F32, value);
    match operation {
        UnaryOperation::Negate => {
            let result = function.ins().fneg(narrowed);
            function.ins().fpromote(types::F64, result)
        }
        UnaryOperation::Abs => {
            let result = function.ins().fabs(narrowed);
            function.ins().fpromote(types::F64, result)
        }
        UnaryOperation::Sqrt => {
            let result = function.ins().sqrt(narrowed);
            function.ins().fpromote(types::F64, result)
        }
        UnaryOperation::BitNot => {
            let integer = function.ins().fcvt_to_sint_sat(types::I32, narrowed);
            let inverted = function.ins().bnot(integer);
            let mask = function.ins().iconst(types::I32, 0x00ff_ffff);
            let masked = function.ins().band(inverted, mask);
            let result = function.ins().fcvt_from_sint(types::F32, masked);
            function.ins().fpromote(types::F64, result)
        }
        UnaryOperation::Sin
        | UnaryOperation::Cos
        | UnaryOperation::Tan
        | UnaryOperation::ArcSin
        | UnaryOperation::ArcCos
        | UnaryOperation::ArcTan
        | UnaryOperation::NaturalLog => {
            let opcode = match operation {
                UnaryOperation::Sin => 0,
                UnaryOperation::Cos => 1,
                UnaryOperation::Tan => 2,
                UnaryOperation::ArcSin => 3,
                UnaryOperation::ArcCos => 4,
                UnaryOperation::ArcTan => 5,
                UnaryOperation::NaturalLog => 6,
                _ => unreachable!(),
            };
            let mut signature = Signature::new(function.func.signature.call_conv);
            signature.params.push(AbiParam::new(types::I32));
            signature.params.push(AbiParam::new(types::F64));
            signature.returns.push(AbiParam::new(types::F64));
            let signature = function.import_signature(signature);
            let callee = function
                .ins()
                .iconst(types::I64, dm_unary_math as *const () as usize as i64);
            let opcode = function.ins().iconst(types::I32, opcode);
            let call = function
                .ins()
                .call_indirect(signature, callee, &[opcode, value]);
            function.inst_results(call)[0]
        }
        _ => unreachable!(),
    }
}

fn numeric_unary_supported(operation: UnaryOperation) -> bool {
    matches!(
        operation,
        UnaryOperation::BooleanNot
            | UnaryOperation::Negate
            | UnaryOperation::BitNot
            | UnaryOperation::Abs
            | UnaryOperation::Sqrt
            | UnaryOperation::Sin
            | UnaryOperation::Cos
            | UnaryOperation::Tan
            | UnaryOperation::ArcSin
            | UnaryOperation::ArcCos
            | UnaryOperation::ArcTan
            | UnaryOperation::NaturalLog
    )
}

/// Owns executable memory for compiled procedures. Function pointers remain
/// valid only while this value is alive.
pub struct CompiledModule {
    module: JITModule,
    /// Ordinary effectful code lives in a separate arena. Keeping its lazy PLT
    /// close to its own code avoids exhausting x86-64's signed PC-relative
    /// span after the large full-resumable arena has already been finalized.
    ordinary_module: JITModule,
    functions: BTreeMap<u32, (u16, NumericFn, ReturnKind, Option<usize>)>,
    atomic_rejected: BTreeSet<u32>,
    resumable: BTreeMap<u32, ResumableCode>,
    regions: BTreeMap<(u32, u32, usize), ResumableCode>,
    region_arities: BTreeMap<u32, u16>,
    empty_string_ids: BTreeSet<u32>,
    direct_call_functions: BTreeSet<u32>,
    procedure_effects: BTreeMap<u32, ProcedureEffects>,
    procedure_safepoint_liveness:
        BTreeMap<u32, BTreeMap<(BlockId, Option<usize>), BTreeSet<ValueId>>>,
    full_state_count: usize,
    full_resumable: BTreeMap<u32, FullResumableCode>,
    ordinary_effectful: BTreeMap<u32, OrdinaryEffectfulCode>,
    ordinary_effectful_rejected: BTreeSet<u32>,
    stats: CompilationStats,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CompilationStats {
    pub procedures: usize,
    pub rejected_effects: usize,
    pub rejected_cfg: usize,
    pub rejected_exceptions: usize,
    pub rejected_operations: usize,
    pub compiled: usize,
    pub atomic_compiled: usize,
    pub resumable_compiled: usize,
    /// Complete instruction/terminator-addressable procedure dispatchers.
    pub full_resumable_compiled: usize,
    /// Full-dispatcher instruction states executed without a host exit.
    pub full_direct_states: usize,
    pub regions_compiled: usize,
    /// Valid one-instruction intervals left in MIR because another native
    /// interval already gives the procedure a profitable native tier.
    pub regions_skipped_unprofitable: usize,
    pub unsupported_kinds: BTreeMap<&'static str, usize>,
}

/// Relocatable, process-independent lowering product for the full-native
/// dispatcher tier. It contains no executable addresses or JIT identifiers;
/// those are recreated in the current process after cache validation.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NativeLoweringCache {
    schema: u32,
    full_state_count: usize,
    procedures: BTreeMap<u32, PendingFullResumableCode>,
}

const NATIVE_LOWERING_CACHE_SCHEMA: u32 = 1;

impl CompiledModule {
    pub fn build_native_lowering_cache(mir: &MirModule) -> Result<NativeLoweringCache, JitError> {
        let mut flags = settings::builder();
        flags
            .set("use_colocated_libcalls", "false")
            .expect("known Cranelift flag");
        flags.set("is_pic", "false").expect("known Cranelift flag");
        let isa = cranelift_native::builder()
            .unwrap_or_else(|message| panic!("host machine is not supported: {message}"))
            .finish(settings::Flags::new(flags))?;
        let mut module = JITModule::new(JITBuilder::with_isa(isa, default_libcall_names()));
        let empty_string_ids = mir
            .strings
            .iter()
            .enumerate()
            .filter_map(|(index, value)| value.is_empty().then_some(index as u32))
            .collect::<BTreeSet<_>>();
        let mut full_state_count = 0usize;
        let mut procedures = BTreeMap::new();
        for procedure in &mir.procedures {
            let states = full_state_layout(procedure);
            full_state_count = full_state_count.saturating_add(states.len());
            let pending = compile_full_resumable_dispatcher(
                &mut module,
                procedure,
                &states,
                &empty_string_ids,
                false,
            )?;
            debug_assert!(pending.function_id.is_none());
            procedures.insert(procedure.id, pending);
        }
        Ok(NativeLoweringCache {
            schema: NATIVE_LOWERING_CACHE_SCHEMA,
            full_state_count,
            procedures,
        })
    }

    pub fn compile(mir: &MirModule) -> Result<Self, JitError> {
        let (optimized, _) = rustydream_ir::optimize::optimize_module(mir);
        Self::compile_optimized(&optimized)
    }

    /// Compile MIR which has already passed the semantics-preserving optimizer.
    /// Tooling can use this to avoid cloning and optimizing a large module twice.
    pub fn compile_optimized(mir: &MirModule) -> Result<Self, JitError> {
        Self::compile_optimized_mode(mir, true)
    }

    /// Compile only the complete procedure state machines. Full-native mode
    /// never enters the legacy atomic/region tier, and omitting that duplicate
    /// code keeps large worlds inside x86-64's PC-relative JIT span.
    pub fn compile_optimized_full_only(mir: &MirModule) -> Result<Self, JitError> {
        Self::compile_optimized_mode(mir, false)
    }

    pub fn compile_optimized_full_only_with_analysis(
        mir: &MirModule,
        analysis: &rustydream_ir::analysis::ModuleAnalysis,
    ) -> Result<Self, JitError> {
        Self::compile_optimized_mode_with_analysis(mir, false, Some(analysis), None)
    }

    pub fn compile_optimized_full_only_with_analysis_and_lowering(
        mir: &MirModule,
        analysis: &rustydream_ir::analysis::ModuleAnalysis,
        lowering: &NativeLoweringCache,
    ) -> Result<Self, JitError> {
        Self::compile_optimized_mode_with_analysis(mir, false, Some(analysis), Some(lowering))
    }

    fn compile_optimized_mode(mir: &MirModule, compile_legacy: bool) -> Result<Self, JitError> {
        Self::compile_optimized_mode_with_analysis(mir, compile_legacy, None, None)
    }

    fn compile_optimized_mode_with_analysis(
        mir: &MirModule,
        compile_legacy: bool,
        cached_analysis: Option<&rustydream_ir::analysis::ModuleAnalysis>,
        cached_lowering: Option<&NativeLoweringCache>,
    ) -> Result<Self, JitError> {
        let mut builder = if compile_legacy {
            JITBuilder::new(default_libcall_names())?
        } else {
            // The full-only module contains no direct cross-function calls;
            // all runtime traffic is through explicit helper pointers. PIC's
            // per-function GOT/PLT pair can land more than 2 GiB apart on
            // fragmented Windows address spaces and Cranelift 0.116 panics
            // while encoding that displacement. Non-PIC removes that unused
            // table and remains safe for independently promoted bodies.
            let mut flags = settings::builder();
            flags
                .set("use_colocated_libcalls", "false")
                .expect("known Cranelift flag");
            flags.set("is_pic", "false").expect("known Cranelift flag");
            let isa = cranelift_native::builder()
                .unwrap_or_else(|message| panic!("host machine is not supported: {message}"))
                .finish(settings::Flags::new(flags))?;
            JITBuilder::with_isa(isa, default_libcall_names())
        };
        if compile_legacy {
            builder.symbol(
                "rustydream_dm_numeric_modulus",
                dm_numeric_modulus as *const u8,
            );
        }
        let mut module = JITModule::new(builder);
        let modulus_function = if compile_legacy {
            let mut modulus_signature = module.make_signature();
            modulus_signature.params.push(AbiParam::new(types::F64));
            modulus_signature.params.push(AbiParam::new(types::F64));
            modulus_signature.returns.push(AbiParam::new(types::F64));
            Some(module.declare_function(
                "rustydream_dm_numeric_modulus",
                Linkage::Import,
                &modulus_signature,
            )?)
        } else {
            None
        };
        let owned_analysis;
        let analysis = if let Some(analysis) = cached_analysis {
            analysis
        } else {
            owned_analysis = analyze_module(mir);
            &owned_analysis
        };
        // Legacy cross-procedure lowering needs all layouts simultaneously.
        // Full-only mode consumes one procedure at a time so a large world
        // never retains a second complete tree of state-position maps.
        let full_states = compile_legacy.then(|| {
            mir.procedures
                .iter()
                .map(|procedure| (procedure.id, full_state_layout(procedure)))
                .collect::<BTreeMap<u32, BTreeMap<FullStatePosition, u32>>>()
        });
        if cached_lowering.is_some_and(|cache| {
            cache.schema != NATIVE_LOWERING_CACHE_SCHEMA
                || cache.procedures.len() != mir.procedures.len()
        }) {
            return Err(JitError::Ineligible {
                procedure: u32::MAX,
                reason: "cached native lowering schema or procedure count mismatch".into(),
            });
        }
        let mut full_state_count = cached_lowering.map_or_else(
            || {
                full_states
                    .as_ref()
                    .map(|states| states.values().map(BTreeMap::len).sum())
                    .unwrap_or(0)
            },
            |cache| cache.full_state_count,
        );
        let empty_string_ids = mir
            .strings
            .iter()
            .enumerate()
            .filter_map(|(index, value)| value.is_empty().then_some(index as u32))
            .collect::<BTreeSet<_>>();
        let mut pending_full_resumable = BTreeMap::new();
        let mut pending_functions = BTreeMap::new();
        let mut pending_resumable = BTreeMap::new();
        let mut pending_regions = BTreeMap::new();
        let mut pending_direct_callers = Vec::new();
        let mut direct_call_functions = BTreeSet::new();
        let mut stats = CompilationStats {
            procedures: mir.procedures.len(),
            ..Default::default()
        };

        for procedure in &mir.procedures {
            let pending = if let Some(cache) = cached_lowering {
                let pending = cache
                    .procedures
                    .get(&procedure.id)
                    .cloned()
                    .ok_or_else(|| JitError::Ineligible {
                        procedure: procedure.id,
                        reason: "cached native lowering omitted procedure".into(),
                    })?;
                if pending.arity != procedure.argument_count
                    || pending.local_count != usize::from(procedure.local_count)
                {
                    return Err(JitError::Ineligible {
                        procedure: procedure.id,
                        reason: "cached native lowering signature mismatch".into(),
                    });
                }
                pending
            } else {
                let owned_states;
                let states = if let Some(full_states) = &full_states {
                    full_states
                        .get(&procedure.id)
                        .expect("full state layout was built for every procedure")
                } else {
                    owned_states = full_state_layout(procedure);
                    full_state_count += owned_states.len();
                    &owned_states
                };
                compile_full_resumable_dispatcher(
                    &mut module,
                    procedure,
                    states,
                    &empty_string_ids,
                    compile_legacy,
                )?
            };
            pending_full_resumable.insert(procedure.id, pending);
            let facts = &analysis.procedures[&procedure.id];
            if let Err((source, target)) = verify_safepoints(procedure, facts) {
                return Err(JitError::Ineligible {
                    procedure: procedure.id,
                    reason: format!(
                        "CFG cycle edge {:?} -> {:?} is missing a verified safepoint",
                        source, target
                    ),
                });
            }
            // Production installs only compact full-native entries here.
            // Ordinary pure procedures are compiled on first execution by
            // `promote_atomic_procedure`; eagerly compiling tens of thousands
            // of cold leaves made native-tier construction scale with world
            // size rather than the live call graph.
            if !compile_legacy {
                if lazy_atomic_candidate(procedure, facts.effects) {
                    let mut signature = module.make_signature();
                    signature
                        .params
                        .push(AbiParam::new(module.target_config().pointer_type()));
                    signature.returns.push(AbiParam::new(types::F64));
                    module.declare_function(
                        &format!("dm_proc_{}", procedure.id),
                        Linkage::Local,
                        &signature,
                    )?;
                }
                continue;
            }
            if semantic_stub_candidate(procedure) {
                // This is executable only through the canonical host/native
                // dispatcher. Keeping it out of every native function map
                // also prevents direct callers from resolving it as a leaf.
                stats.rejected_effects += 1;
                continue;
            }
            // Delay the small, closed subset of statically addressed calls
            // whose entire graph can be proven atomic. Analysis may propagate
            // a leaf callee's purity, so this check intentionally precedes the
            // general purity split.
            if direct_call_candidate(procedure) {
                let mut signature = module.make_signature();
                signature
                    .params
                    .push(AbiParam::new(module.target_config().pointer_type()));
                signature.params.extend([
                    AbiParam::new(module.target_config().pointer_type()),
                    AbiParam::new(module.target_config().pointer_type()),
                ]);
                signature.returns.push(AbiParam::new(types::F64));
                let id = module.declare_function(
                    &format!("dm_proc_{}", procedure.id),
                    Linkage::Local,
                    &signature,
                )?;
                pending_direct_callers.push((procedure, id));
                continue;
            }
            if !facts.effects.pure_non_suspending() {
                let (regions, skipped_unprofitable) = compile_reentry_regions(
                    &mut module,
                    procedure,
                    modulus_function.expect("legacy compilation declared modulus helper"),
                )
                .map_err(|error| match error {
                    JitError::Ineligible { reason, .. } => JitError::Ineligible {
                        procedure: procedure.id,
                        reason,
                    },
                    other => other,
                })?;
                stats.regions_skipped_unprofitable += skipped_unprofitable;
                let mut compiled_procedure = false;
                if let Some(code) = compile_entry_region(&mut module, procedure)? {
                    pending_resumable.insert(procedure.id, code);
                    compiled_procedure = true;
                    stats.regions_compiled += 1;
                }
                for (key, code) in regions {
                    pending_regions.insert(key, code);
                    compiled_procedure = true;
                    stats.regions_compiled += 1;
                }
                if compiled_procedure {
                    stats.compiled += 1;
                } else {
                    stats.rejected_effects += 1;
                }
                continue;
            }
            if procedure.blocks.len() != 1 {
                if procedure
                    .blocks
                    .iter()
                    .any(|block| block.exception.is_some())
                {
                    stats.rejected_exceptions += 1;
                    continue;
                }
                if facts
                    .safepoints
                    .iter()
                    .any(|point| point.kind == SafepointKind::LoopBackedge)
                {
                    if let Some(code) = compile_resumable_cfg(&mut module, procedure)? {
                        pending_resumable.insert(procedure.id, code);
                        stats.compiled += 1;
                        stats.resumable_compiled += 1;
                    } else {
                        stats.rejected_cfg += 1;
                    }
                    continue;
                }
                if let Some((function_id, return_kind)) =
                    compile_acyclic_cfg(&mut module, procedure)?
                {
                    pending_functions.insert(
                        procedure.id,
                        (procedure.argument_count, function_id, return_kind, None),
                    );
                    stats.compiled += 1;
                    stats.atomic_compiled += 1;
                } else {
                    stats.rejected_operations += 1;
                    *stats
                        .unsupported_kinds
                        .entry("multi-block value flow")
                        .or_default() += 1;
                }
                continue;
            }
            if procedure.blocks[0].exception.is_some() {
                stats.rejected_exceptions += 1;
                continue;
            }
            let block = &procedure.blocks[0];
            let Terminator::Return { value: returned } = block.terminator else {
                stats.rejected_cfg += 1;
                continue;
            };

            let mut context = module.make_context();
            context
                .func
                .signature
                .params
                .push(AbiParam::new(module.target_config().pointer_type()));
            context.func.signature.params.extend([
                AbiParam::new(module.target_config().pointer_type()),
                AbiParam::new(module.target_config().pointer_type()),
            ]);
            context
                .func
                .signature
                .returns
                .push(AbiParam::new(types::F64));
            let name = format!("dm_proc_{}", procedure.id);
            let function_id =
                module.declare_function(&name, Linkage::Local, &context.func.signature)?;
            let mut builder_context = FunctionBuilderContext::new();
            let mut function = FunctionBuilder::new(&mut context.func, &mut builder_context);
            let entry = function.create_block();
            function.append_block_params_for_function_params(entry);
            function.switch_to_block(entry);
            function.seal_block(entry);
            let argument_tag_base = function.block_params(entry)[1];
            let result_tag_ptr = function.block_params(entry)[2];
            let mut values = BTreeMap::new();
            let mut value_kinds = BTreeMap::new();
            let mut local_values = BTreeMap::new();
            let mut argument_values = BTreeMap::new();
            let mut payload_only_dynamic_values = BTreeSet::new();
            let mut dynamic_value_tags = BTreeMap::new();
            let mut payload_only_dynamic_locals = BTreeSet::new();
            let mut eligible = true;
            for instruction in &block.instructions {
                if let Operation::Store { place, value } = &instruction.operation {
                    let Some(native_value) = values.get(value).copied() else {
                        eligible = false;
                        break;
                    };
                    let Some(kind) = value_kinds.get(value).copied() else {
                        eligible = false;
                        break;
                    };
                    match place {
                        Place::Local(index) if u16::from(*index) < procedure.local_count => {
                            local_values.insert(*index, (native_value, kind));
                            if payload_only_dynamic_values.contains(value) {
                                payload_only_dynamic_locals.insert(*index);
                            } else {
                                payload_only_dynamic_locals.remove(index);
                            }
                        }
                        Place::Argument(index) if u16::from(*index) < procedure.argument_count => {
                            argument_values.insert(*index, (native_value, kind));
                        }
                        _ => {
                            eligible = false;
                            break;
                        }
                    }
                    continue;
                }
                let Some(result) = instruction.result else {
                    eligible = false;
                    break;
                };
                let value = match &instruction.operation {
                    Operation::Constant {
                        value: ConstantValue::Number(value),
                    } => {
                        value_kinds.insert(result, ReturnKind::Number);
                        function.ins().f64const(f64::from(*value))
                    }
                    Operation::Constant {
                        value: ConstantValue::Null,
                    } => {
                        value_kinds.insert(result, ReturnKind::Null);
                        function.ins().f64const(0.0)
                    }
                    Operation::Constant { value } => {
                        let payload = match value {
                            ConstantValue::String(id)
                            | ConstantValue::Type(id)
                            | ConstantValue::Resource(id)
                            | ConstantValue::Procedure(id) => *id,
                            ConstantValue::Null | ConstantValue::Number(_) => unreachable!(),
                        };
                        value_kinds.insert(
                            result,
                            match value {
                                ConstantValue::String(_) => ReturnKind::String,
                                ConstantValue::Type(_) => ReturnKind::Type,
                                ConstantValue::Resource(_) => ReturnKind::Resource,
                                ConstantValue::Procedure(_) => ReturnKind::Procedure,
                                _ => unreachable!(),
                            },
                        );
                        function.ins().f64const(f64::from(payload))
                    }
                    Operation::Load {
                        place: Place::Argument(index),
                    } if u16::from(*index) < procedure.argument_count => {
                        let static_kind = match instruction.result_type {
                            Some(ValueType::Null) => Some(ReturnKind::Null),
                            Some(ValueType::Number) => Some(ReturnKind::Number),
                            Some(ValueType::String) => Some(ReturnKind::String),
                            Some(ValueType::Type) => Some(ReturnKind::Type),
                            Some(ValueType::Resource) => Some(ReturnKind::Resource),
                            Some(ValueType::Procedure) => Some(ReturnKind::Procedure),
                            _ => None,
                        };
                        if static_kind.is_none() {
                            payload_only_dynamic_values.insert(result);
                            let tag = function.ins().load(
                                types::I8,
                                MemFlags::trusted(),
                                argument_tag_base,
                                i32::from(*index),
                            );
                            dynamic_value_tags.insert(result, tag);
                        }
                        value_kinds.insert(result, static_kind.unwrap_or(ReturnKind::Number));
                        if let Some((value, kind)) = argument_values.get(index).copied() {
                            value_kinds.insert(result, kind);
                            value
                        } else {
                            let base = function.block_params(entry)[0];
                            function.ins().load(
                                types::F64,
                                MemFlags::trusted(),
                                base,
                                i32::from(*index) * 8,
                            )
                        }
                    }
                    Operation::Load {
                        place: Place::Local(index),
                    } if u16::from(*index) < procedure.local_count => {
                        let Some((value, kind)) = local_values.get(index).copied() else {
                            eligible = false;
                            break;
                        };
                        if payload_only_dynamic_locals.contains(index) {
                            payload_only_dynamic_values.insert(result);
                        }
                        value_kinds.insert(result, kind);
                        value
                    }
                    Operation::Binary {
                        operation,
                        lhs,
                        rhs,
                    } => {
                        let (lhs_id, rhs_id) = (*lhs, *rhs);
                        let (Some(lhs), Some(rhs)) =
                            (values.get(lhs).copied(), values.get(rhs).copied())
                        else {
                            eligible = false;
                            break;
                        };
                        let native_result = match operation {
                            BinaryOperation::Add
                            | BinaryOperation::Subtract
                            | BinaryOperation::Multiply => {
                                let numeric = |kind: Option<&ReturnKind>| {
                                    matches!(kind, Some(ReturnKind::Number | ReturnKind::Null))
                                };
                                if !numeric(value_kinds.get(&lhs_id))
                                    || !numeric(value_kinds.get(&rhs_id))
                                {
                                    eligible = false;
                                    break;
                                }
                                match operation {
                                    BinaryOperation::Add => function.ins().fadd(lhs, rhs),
                                    BinaryOperation::Subtract => function.ins().fsub(lhs, rhs),
                                    BinaryOperation::Multiply => function.ins().fmul(lhs, rhs),
                                    _ => unreachable!(),
                                }
                            }
                            BinaryOperation::Equal
                            | BinaryOperation::NotEqual
                            | BinaryOperation::Less
                            | BinaryOperation::LessEqual
                            | BinaryOperation::Greater
                            | BinaryOperation::GreaterEqual => {
                                let (Some(lhs_kind), Some(rhs_kind)) =
                                    (value_kinds.get(&lhs_id), value_kinds.get(&rhs_id))
                                else {
                                    eligible = false;
                                    break;
                                };
                                if !comparable_kinds(*lhs_kind, *rhs_kind) {
                                    eligible = false;
                                    break;
                                }
                                if !matches!(
                                    operation,
                                    BinaryOperation::Equal | BinaryOperation::NotEqual
                                ) && !matches!(
                                    (lhs_kind, rhs_kind),
                                    (
                                        ReturnKind::Number | ReturnKind::Null,
                                        ReturnKind::Number | ReturnKind::Null
                                    )
                                ) {
                                    eligible = false;
                                    break;
                                }
                                lower_numeric_comparison(&mut function, *operation, lhs, rhs)
                            }
                            _ => {
                                eligible = false;
                                break;
                            }
                        };
                        value_kinds.insert(result, ReturnKind::Number);
                        native_result
                    }
                    Operation::Unary { operation, value } => {
                        let value_id = *value;
                        let Some(value) = values.get(value).copied() else {
                            eligible = false;
                            break;
                        };
                        if *operation == UnaryOperation::IsNull {
                            if payload_only_dynamic_values.contains(&value_id) {
                                let Some(tag) = dynamic_value_tags.get(&value_id).copied() else {
                                    eligible = false;
                                    break;
                                };
                                let predicate =
                                    function
                                        .ins()
                                        .icmp_imm(IntCC::Equal, tag, i64::from(TAG_NULL));
                                let native_result =
                                    function.ins().fcvt_from_uint(types::F64, predicate);
                                value_kinds.insert(result, ReturnKind::Number);
                                native_result
                            } else {
                                let Some(kind) = value_kinds.get(&value_id) else {
                                    eligible = false;
                                    break;
                                };
                                let native_result = function
                                    .ins()
                                    .f64const(f64::from((*kind == ReturnKind::Null) as u8));
                                value_kinds.insert(result, ReturnKind::Number);
                                native_result
                            }
                        } else if !numeric_unary_supported(*operation)
                            || !matches!(
                                value_kinds.get(&value_id),
                                Some(ReturnKind::Number | ReturnKind::Null)
                            )
                        {
                            eligible = false;
                            break;
                        } else {
                            let native_result =
                                lower_numeric_unary(&mut function, *operation, value);
                            value_kinds.insert(result, ReturnKind::Number);
                            native_result
                        }
                    }
                    Operation::Discard { value: source } => {
                        let Some(value) = values.get(source).copied() else {
                            eligible = false;
                            break;
                        };
                        if payload_only_dynamic_values.contains(source) {
                            payload_only_dynamic_values.insert(result);
                        }
                        value
                    }
                    _ => {
                        eligible = false;
                        break;
                    }
                };
                values.insert(result, value);
            }
            let Some(returned_value) = values.get(&returned).copied().filter(|_| eligible) else {
                stats.rejected_operations += 1;
                let kind = block
                    .instructions
                    .iter()
                    .find_map(|instruction| {
                        unsupported_kind(&instruction.operation, procedure.argument_count)
                    })
                    .unwrap_or("invalid value flow");
                *stats.unsupported_kinds.entry(kind).or_default() += 1;
                continue;
            };
            let Some(return_kind) = value_kinds.get(&returned).copied() else {
                stats.rejected_operations += 1;
                *stats
                    .unsupported_kinds
                    .entry("dynamic return type")
                    .or_default() += 1;
                continue;
            };
            let result_tag = function
                .ins()
                .iconst(types::I8, i64::from(return_kind_tag(return_kind)));
            function
                .ins()
                .store(MemFlags::trusted(), result_tag, result_tag_ptr, 0);
            function.ins().return_(&[returned_value]);
            function.finalize();
            module.define_function(function_id, &mut context)?;
            module.clear_context(&mut context);
            pending_functions.insert(
                procedure.id,
                (
                    procedure.argument_count,
                    function_id,
                    return_kind,
                    Some(block.instructions.len()),
                ),
            );
            stats.compiled += 1;
            stats.atomic_compiled += 1;
        }
        // Resolve only an acyclic, already-compiled call graph.  Iteration is
        // deliberately topological: recursion and cycles never become native.
        let mut unresolved = pending_direct_callers;
        loop {
            let mut progress = false;
            let mut next = Vec::new();
            for (procedure, function_id) in unresolved {
                if let Some((return_kind, fuel_cost)) =
                    compile_direct_caller(&mut module, procedure, function_id, &pending_functions)?
                {
                    pending_functions.insert(
                        procedure.id,
                        (
                            procedure.argument_count,
                            function_id,
                            return_kind,
                            Some(fuel_cost),
                        ),
                    );
                    direct_call_functions.insert(procedure.id);
                    stats.compiled += 1;
                    stats.atomic_compiled += 1;
                    progress = true;
                } else {
                    next.push((procedure, function_id));
                }
            }
            if !progress {
                stats.rejected_operations += next.len();
                if !next.is_empty() {
                    *stats
                        .unsupported_kinds
                        .entry("native call graph")
                        .or_default() += next.len();
                }
                break;
            }
            unresolved = next;
        }
        module.finalize_definitions()?;
        let functions = pending_functions
            .into_iter()
            .map(
                |(procedure, (arity, function_id, return_kind, fuel_cost))| {
                    let pointer = module.get_finalized_function(function_id);
                    let callable: NumericFn = unsafe { std::mem::transmute(pointer) };
                    (procedure, (arity, callable, return_kind, fuel_cost))
                },
            )
            .collect();
        let resumable = pending_resumable
            .into_iter()
            .map(|(procedure, code)| {
                let pointer = module.get_finalized_function(code.function_id);
                let function: ResumableFn = unsafe { std::mem::transmute(pointer) };
                let local_base = code.local_slot_base.unwrap_or(code.slot_count);
                let required_frame_spills = code
                    .required_spills
                    .iter()
                    .chain(&code.required_tag_spills)
                    .copied()
                    .filter(|index| *index < local_base)
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect();
                let required_locals = code
                    .required_spills
                    .iter()
                    .chain(&code.required_tag_spills)
                    .copied()
                    .filter_map(|index| index.checked_sub(local_base))
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect();
                (
                    procedure,
                    ResumableCode {
                        arity: code.arity,
                        function,
                        slot_count: code.slot_count,
                        entry_state: code.entry_state,
                        return_kind: code.return_kind,
                        deopt_instruction: code.deopt_instruction,
                        host_request_instruction: code.host_request_instruction,
                        guard_deopt_instruction: code.guard_deopt_instruction,
                        guard_valid_spills: code.guard_valid_spills,
                        fuel_cost: code.fuel_cost,
                        valid_spills_by_state: code.valid_spills_by_state,
                        required_spills: code.required_spills,
                        required_tag_spills: code.required_tag_spills,
                        required_arguments: code.required_arguments,
                        required_frame_spills,
                        required_locals,
                        argument_tag_base: code.argument_tag_base,
                        local_slot_base: code.local_slot_base,
                        local_count: code.local_count,
                        written_locals: code.written_locals,
                    },
                )
            })
            .collect();
        let regions: BTreeMap<(u32, u32, usize), ResumableCode> = pending_regions
            .into_iter()
            .map(|(key, code)| {
                let pointer = module.get_finalized_function(code.function_id);
                let function: ResumableFn = unsafe { std::mem::transmute(pointer) };
                let local_base = code.local_slot_base.unwrap_or(code.slot_count);
                let required_frame_spills = code
                    .required_spills
                    .iter()
                    .chain(&code.required_tag_spills)
                    .copied()
                    .filter(|index| *index < local_base)
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect();
                let required_locals = code
                    .required_spills
                    .iter()
                    .chain(&code.required_tag_spills)
                    .copied()
                    .filter_map(|index| index.checked_sub(local_base))
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect();
                (
                    key,
                    ResumableCode {
                        arity: code.arity,
                        function,
                        slot_count: code.slot_count,
                        entry_state: code.entry_state,
                        return_kind: code.return_kind,
                        deopt_instruction: code.deopt_instruction,
                        host_request_instruction: code.host_request_instruction,
                        guard_deopt_instruction: code.guard_deopt_instruction,
                        guard_valid_spills: code.guard_valid_spills,
                        fuel_cost: code.fuel_cost,
                        valid_spills_by_state: code.valid_spills_by_state,
                        required_spills: code.required_spills,
                        required_tag_spills: code.required_tag_spills,
                        required_arguments: code.required_arguments,
                        required_frame_spills,
                        required_locals,
                        argument_tag_base: code.argument_tag_base,
                        local_slot_base: code.local_slot_base,
                        local_count: code.local_count,
                        written_locals: code.written_locals,
                    },
                )
            })
            .collect();
        let full_resumable: BTreeMap<u32, FullResumableCode> = pending_full_resumable
            .into_iter()
            .map(|(procedure, code)| {
                let function = if let Some(function_id) = code.function_id {
                    let pointer = module.get_finalized_function(function_id);
                    unsafe { std::mem::transmute(pointer) }
                } else {
                    full_runtime_site_trampoline as FullResumableFn
                };
                let state_count = code.runtime_sites.len();
                let mut instruction_results = vec![None; state_count];
                for (state, result) in code.instruction_results {
                    instruction_results[state as usize] = result;
                }
                let mut sequential_successors = vec![None; state_count];
                for (state, successor) in code.sequential_successors {
                    sequential_successors[state as usize] = Some(successor);
                }
                let mut host_requests = vec![None; state_count];
                for (state, request) in code.host_requests {
                    host_requests[state as usize] = Some(request);
                }
                (
                    procedure,
                    FullResumableCode {
                        arity: code.arity,
                        function,
                        runtime_sites: code.runtime_sites,
                        block_entry_states: code.block_entry_states,
                        entry_state: code.entry_state,
                        instruction_results,
                        sequential_successors,
                        direct_results: code.direct_results,
                        direct_returns: code.direct_returns,
                        edge_transfers: code.edge_transfers,
                        resolved_enumerators: code.resolved_enumerators,
                        resolved_dereferences: code.resolved_dereferences,
                        resolved_create_lists: code.resolved_create_lists,
                        resolved_create_objects: code.resolved_create_objects,
                        resolved_initial_fields: code.resolved_initial_fields,
                        resolved_associative_lists: code.resolved_associative_lists,
                        resolved_reference_stores: code.resolved_reference_stores,
                        resolved_reference_appends: code.resolved_reference_appends,
                        resolved_global_vars: code.resolved_global_vars,
                        resolved_picks: code.resolved_picks,
                        resolved_index_dereferences: code.resolved_index_dereferences,
                        resolved_local_loads: code.resolved_local_loads,
                        resolved_local_stores: code.resolved_local_stores,
                        direct_argument_sources: code.direct_argument_sources,
                        direct_return_value_sources: code.direct_return_value_sources,
                        direct_local_stores: code.direct_local_stores,
                        direct_local_sources: code.direct_local_sources,
                        direct_spills: code.direct_spills,
                        direct_locals: code.direct_locals,
                        resident_root_slots: code.resident_root_slots,
                        safepoint_states: code.safepoint_states,
                        host_requests,
                        direct_slot_count: code.direct_slot_count,
                        argument_tag_base: code.argument_tag_base,
                        local_slot_base: code.local_slot_base,
                        return_value_slot: code.return_value_slot,
                        local_count: code.local_count,
                        direct_state_count: code.direct_state_count,
                    },
                )
            })
            .collect();
        stats.full_resumable_compiled = full_resumable.len();
        stats.full_direct_states = full_resumable
            .values()
            .map(|code| code.direct_state_count)
            .sum();
        let procedure_arities: BTreeMap<_, _> = mir
            .procedures
            .iter()
            .map(|procedure| (procedure.id, procedure.argument_count))
            .collect();
        let region_arities = regions
            .keys()
            .filter_map(|(procedure, _, _)| {
                procedure_arities
                    .get(procedure)
                    .copied()
                    .map(|arity| (*procedure, arity))
            })
            .collect();
        let procedure_effects = analysis
            .procedures
            .iter()
            .map(|(procedure, facts)| (*procedure, facts.effects))
            .collect();
        let procedure_safepoint_liveness = analysis
            .procedures
            .iter()
            .map(|(procedure, facts)| (*procedure, facts.live_at_safepoints.clone()))
            .collect();
        // Ordinary functions call each other directly and do not use imported
        // process symbols. Avoid Cranelift JIT's PIC PLT/GOT allocation: on a
        // fragmented Windows address space those independently allocated
        // tables can exceed the signed 32-bit RIP-relative displacement.
        let mut ordinary_flags = settings::builder();
        ordinary_flags
            .set("use_colocated_libcalls", "false")
            .expect("known Cranelift flag");
        ordinary_flags
            .set("is_pic", "false")
            .expect("known Cranelift flag");
        let ordinary_isa = cranelift_native::builder()
            .unwrap_or_else(|message| panic!("host machine is not supported: {message}"))
            .finish(settings::Flags::new(ordinary_flags))?;
        let ordinary_module =
            JITModule::new(JITBuilder::with_isa(ordinary_isa, default_libcall_names()));
        Ok(Self {
            module,
            ordinary_module,
            functions,
            atomic_rejected: BTreeSet::new(),
            resumable,
            regions,
            region_arities,
            empty_string_ids,
            direct_call_functions,
            procedure_effects,
            procedure_safepoint_liveness,
            full_state_count,
            full_resumable,
            ordinary_effectful: BTreeMap::new(),
            ordinary_effectful_rejected: BTreeSet::new(),
            stats,
        })
    }

    fn native_parts(&self, value: NativeValue) -> (f64, u8) {
        match value {
            NativeValue::String(id) if self.empty_string_ids.contains(&id) => {
                (f64::from(id), TAG_EMPTY_STRING)
            }
            value => native_parts(value),
        }
    }

    pub fn contains(&self, procedure: u32) -> bool {
        self.functions.contains_key(&procedure)
            || self.resumable.contains_key(&procedure)
            || self.region_arities.contains_key(&procedure)
    }

    pub fn is_direct_call_function(&self, procedure: u32) -> bool {
        self.direct_call_functions.contains(&procedure)
    }

    pub fn full_call_can_run_synchronously(&self, procedure: u32) -> bool {
        self.procedure_effects
            .get(&procedure)
            .is_some_and(|effects| !effects.may_suspend && !effects.may_throw && !effects.spawns)
    }

    pub fn suspension_live_values(
        &self,
        procedure: u32,
        block: BlockId,
        instruction: Option<usize>,
    ) -> Option<Vec<ValueId>> {
        self.procedure_safepoint_liveness
            .get(&procedure)?
            .get(&(block, instruction))
            .map(|values| values.iter().copied().collect())
    }

    pub fn ordinary_local_layout(&self, procedure: u32) -> Option<(usize, usize)> {
        let code = self.ordinary_effectful.get(&procedure)?;
        Some((code.local_slot_base, code.local_count))
    }

    pub fn ordinary_activation_layout(
        &self,
        procedure: u32,
    ) -> Option<(usize, usize, usize, usize)> {
        let code = self.ordinary_effectful.get(&procedure)?;
        Some((
            code.value_slot_count,
            code.local_slot_base,
            code.local_count,
            code.argument_slot_base,
        ))
    }

    /// Convert a dense running activation into suspension storage. Resume
    /// reconstructs the native slots from these sparse canonical values.
    pub fn compact_full_continuation(
        &self,
        continuation: &mut NativeContinuation,
        live_values: &BTreeSet<ValueId>,
    ) -> bool {
        let Some(code) = self.full_resumable.get(&continuation.procedure) else {
            return false;
        };
        for (index, value) in continuation.spills.iter_mut().enumerate() {
            if index != code.return_value_slot && !live_values.contains(&ValueId(index as u32)) {
                *value = None;
            }
        }
        continuation.native_slots.clear();
        continuation.native_tags.clear();
        continuation.native_dirty.clear();
        continuation.native_local_sources.clear();
        continuation.dirty_spills.clear();
        continuation.dirty_locals.clear();
        continuation.resident_roots.clear();
        true
    }

    pub fn full_atomic_call_available(&self, procedure: u32) -> bool {
        self.functions.contains_key(&procedure)
    }

    pub fn accepts_arity(&self, procedure: u32, arity: usize) -> bool {
        self.functions
            .get(&procedure)
            .is_some_and(|(expected, _, _, _)| usize::from(*expected) == arity)
            || self
                .resumable
                .get(&procedure)
                .is_some_and(|code| usize::from(code.arity) == arity)
            || self
                .region_arities
                .get(&procedure)
                .is_some_and(|expected| usize::from(*expected) == arity)
    }

    pub fn invoke_numbers(&self, procedure: u32, arguments: &[f64]) -> Option<NativeValue> {
        // Resumable code must be driven by `poll_numbers`; never give a cyclic
        // procedure an effectively unbounded host-call quantum.
        if self.resumable.contains_key(&procedure) {
            return None;
        }
        let mut fuel = usize::MAX;
        match self.poll_numbers(procedure, arguments, &mut fuel) {
            NativePoll::Complete(value) => Some(value),
            NativePoll::CompleteImplicitReturn
            | NativePoll::Yielded(_)
            | NativePoll::Deoptimized(_)
            | NativePoll::HostRequest(_)
            | NativePoll::NotCompiled => None,
        }
    }

    /// Poll a compiled leaf using the same fuel ownership model as the MIR
    /// interpreter. Current leaf code is atomic after its entry safepoint.
    pub fn poll_numbers(&self, procedure: u32, arguments: &[f64], fuel: &mut usize) -> NativePoll {
        let tagged = arguments
            .iter()
            .copied()
            .map(NativeValue::Number)
            .collect::<Vec<_>>();
        self.poll_values_impl(procedure, arguments, &tagged, fuel)
    }

    /// Poll a compiled procedure with losslessly tagged DM scalar arguments.
    /// Opaque object/list handles intentionally remain outside this ABI.
    pub fn poll_values(
        &self,
        procedure: u32,
        arguments: &[NativeValue],
        fuel: &mut usize,
    ) -> NativePoll {
        let payloads = arguments
            .iter()
            .copied()
            .map(|value| self.native_parts(value))
            .map(|(payload, _)| payload)
            .collect::<Vec<_>>();
        self.poll_values_impl(procedure, &payloads, arguments, fuel)
    }

    fn poll_values_impl(
        &self,
        procedure: u32,
        arguments: &[f64],
        tagged_arguments: &[NativeValue],
        fuel: &mut usize,
    ) -> NativePoll {
        if let Some(code) = self.resumable.get(&procedure) {
            return self.poll_resumable(code, procedure, arguments, tagged_arguments, None, fuel);
        }
        let Some((arity, function, return_kind, fuel_cost)) = self.functions.get(&procedure) else {
            return NativePoll::NotCompiled;
        };
        if usize::from(*arity) != arguments.len() {
            return NativePoll::NotCompiled;
        }
        if fuel_cost.is_none() && *fuel != usize::MAX {
            return NativePoll::NotCompiled;
        }
        let fuel_cost = fuel_cost.unwrap_or(0);
        if *fuel < fuel_cost {
            return NativePoll::Yielded(NativeContinuation {
                procedure,
                tagged_arguments: tagged_arguments.to_vec(),
                arguments: arguments.to_vec(),
                block: None,
                instruction: 0,
                native_state: None,
                host_request: None,
                spills: Vec::new(),
                locals: Vec::new(),
                native_slots: Vec::new(),
                native_tags: Vec::new(),
                native_dirty: Vec::new(),
                native_local_sources: Vec::new(),
                dirty_spills: Vec::new(),
                dirty_locals: Vec::new(),
                resident_roots: Vec::new(),
            });
        }
        *fuel -= fuel_cost;
        let argument_tags = tagged_arguments
            .iter()
            .copied()
            .map(|value| self.native_parts(value))
            .map(|(_, tag)| tag)
            .collect::<Vec<_>>();
        let mut result_tag = TAG_UNDEFINED;
        let result =
            unsafe { function(arguments.as_ptr(), argument_tags.as_ptr(), &mut result_tag) };
        if result_tag != TAG_UNDEFINED {
            return native_from_parts(result, result_tag)
                .map(NativePoll::Complete)
                .unwrap_or(NativePoll::NotCompiled);
        }
        NativePoll::Complete(match return_kind {
            ReturnKind::Null => NativeValue::Null,
            ReturnKind::Number => NativeValue::Number(result),
            ReturnKind::String => NativeValue::String(result as u32),
            ReturnKind::Type => NativeValue::Type(result as u32),
            ReturnKind::Resource => NativeValue::Resource(result as u32),
            ReturnKind::Procedure => NativeValue::Procedure(result as u32),
        })
    }

    pub fn resume(&self, continuation: NativeContinuation, fuel: &mut usize) -> NativePoll {
        if let Some(code) = self.resumable.get(&continuation.procedure) {
            let arguments = continuation.arguments.clone();
            let tagged_arguments = continuation.tagged_arguments.clone();
            return self.poll_resumable(
                code,
                continuation.procedure,
                &arguments,
                &tagged_arguments,
                Some(continuation),
                fuel,
            );
        }
        self.poll_numbers(continuation.procedure, &continuation.arguments, fuel)
    }

    /// Enter a verified native interval from an already-materialized MIR
    /// frame. Dynamic/non-numeric live-ins fail closed and stay in MIR.
    pub fn poll_region(
        &self,
        procedure: u32,
        arguments: &[f64],
        block: u32,
        instruction: usize,
        spills: Vec<Option<NativeValue>>,
        locals: &[Option<NativeValue>],
        fuel: &mut usize,
    ) -> NativePoll {
        let tagged_arguments = arguments
            .iter()
            .copied()
            .map(NativeValue::Number)
            .collect::<Vec<_>>();
        self.poll_region_values(
            procedure,
            &tagged_arguments,
            block,
            instruction,
            spills,
            locals,
            fuel,
        )
    }

    pub fn poll_region_values(
        &self,
        procedure: u32,
        tagged_arguments: &[NativeValue],
        block: u32,
        instruction: usize,
        spills: Vec<Option<NativeValue>>,
        locals: &[Option<NativeValue>],
        fuel: &mut usize,
    ) -> NativePoll {
        let arguments = tagged_arguments
            .iter()
            .copied()
            .map(Some)
            .collect::<Vec<_>>();
        self.poll_region_partial_values(
            procedure,
            &arguments,
            block,
            instruction,
            spills,
            locals,
            fuel,
        )
    }

    /// Enter a region while retaining opaque VM-owned arguments in the MIR
    /// frame. Missing values are accepted only when static region metadata
    /// proves that native code never reads that argument.
    pub fn poll_region_partial_values(
        &self,
        procedure: u32,
        tagged_arguments: &[Option<NativeValue>],
        block: u32,
        instruction: usize,
        mut spills: Vec<Option<NativeValue>>,
        locals: &[Option<NativeValue>],
        fuel: &mut usize,
    ) -> NativePoll {
        let Some(code) = self.regions.get(&(procedure, block, instruction)) else {
            return NativePoll::NotCompiled;
        };
        // Region lowering only admits dynamically typed arguments for
        // tag-aware operations (isnull/boolean truthiness or transport to an
        // exact host boundary). Numeric consumers are rejected during
        // lowering. Therefore require presence here, not a numeric tag; this
        // is what permits opaque entity/list identities to cross a region.
        if code
            .required_arguments
            .iter()
            .any(|index| !matches!(tagged_arguments.get(*index), Some(Some(_))))
        {
            return NativePoll::NotCompiled;
        }
        let materialized_arguments = tagged_arguments
            .iter()
            .copied()
            .map(|value| value.unwrap_or(NativeValue::Null))
            .collect::<Vec<_>>();
        let arguments = materialized_arguments
            .iter()
            .copied()
            .map(native_parts)
            .map(|(payload, _)| payload)
            .collect::<Vec<_>>();
        if let Some(base) = code.local_slot_base {
            spills.resize(code.slot_count, None);
            for (index, value) in locals.iter().copied().enumerate() {
                if base + index < spills.len() {
                    spills[base + index] = value;
                }
            }
        }
        if code.required_spills.iter().any(|index| {
            !matches!(
                spills.get(*index),
                Some(Some(NativeValue::Number(_))) | Some(Some(NativeValue::Null))
            )
        }) {
            return NativePoll::NotCompiled;
        }
        if code
            .required_tag_spills
            .iter()
            .any(|index| !matches!(spills.get(*index), Some(Some(_))))
        {
            return NativePoll::NotCompiled;
        }
        self.poll_resumable(
            code,
            procedure,
            &arguments,
            &materialized_arguments,
            Some(NativeContinuation {
                procedure,
                tagged_arguments: materialized_arguments.clone(),
                arguments: arguments.clone(),
                block: Some(block),
                instruction,
                native_state: None,
                host_request: None,
                spills,
                locals: locals.to_vec(),
                native_slots: Vec::new(),
                native_tags: Vec::new(),
                native_dirty: Vec::new(),
                native_local_sources: Vec::new(),
                dirty_spills: Vec::new(),
                dirty_locals: Vec::new(),
                resident_roots: Vec::new(),
            }),
            fuel,
        )
    }

    pub fn has_region(&self, procedure: u32, block: u32, instruction: usize) -> bool {
        self.regions.contains_key(&(procedure, block, instruction))
    }

    /// Enter or resume the complete native dispatcher for a verified MIR
    /// procedure.  The returned request is always tied to the opaque native
    /// state that produced it, so the VM never has to infer a position from a
    /// region boundary.
    pub fn poll_full_values(
        &self,
        procedure: u32,
        arguments: &[NativeValue],
        continuation: Option<NativeContinuation>,
        fuel: &mut usize,
    ) -> NativePoll {
        self.poll_full_values_with_runtime(
            procedure,
            arguments,
            continuation,
            fuel,
            std::ptr::null_mut(),
            None,
        )
    }

    /// Enter the full dispatcher with a narrow runtime-intrinsic callback.
    /// The callback and context must remain valid for this synchronous poll;
    /// generated code never retains either pointer across a return or yield.
    pub fn poll_full_values_with_runtime(
        &self,
        procedure: u32,
        arguments: &[NativeValue],
        continuation: Option<NativeContinuation>,
        fuel: &mut usize,
        runtime_context: *mut std::ffi::c_void,
        runtime_helpers: Option<&[NativeRuntimeHelper; NATIVE_RUNTIME_HELPER_COUNT]>,
    ) -> NativePoll {
        let Some(code) = self.full_resumable.get(&procedure) else {
            return NativePoll::NotCompiled;
        };
        if arguments.len() < usize::from(code.arity) {
            return NativePoll::NotCompiled;
        }
        let mut state = continuation
            .as_ref()
            .and_then(|continuation| continuation.native_state)
            .unwrap_or(code.entry_state);
        let Some(initial_position) = full_runtime_position(code, state) else {
            return NativePoll::NotCompiled;
        };
        let mut result = 0.0;
        let (initial_block, initial_instruction) = match initial_position {
            FullStatePosition::Instruction { block, instruction } => (block, instruction),
            FullStatePosition::Terminator { block } => (block, 0),
        };
        let mut continuation = continuation.unwrap_or_else(|| NativeContinuation {
            procedure,
            tagged_arguments: Vec::new(),
            arguments: Vec::new(),
            block: Some(initial_block),
            instruction: initial_instruction,
            native_state: Some(state),
            host_request: None,
            spills: Vec::new(),
            locals: Vec::new(),
            native_slots: Vec::new(),
            native_tags: Vec::new(),
            native_dirty: Vec::new(),
            native_local_sources: Vec::new(),
            dirty_spills: Vec::new(),
            dirty_locals: Vec::new(),
            resident_roots: Vec::new(),
        });
        let arguments_changed = continuation.tagged_arguments != arguments;
        if arguments_changed {
            continuation.tagged_arguments.clear();
            continuation.tagged_arguments.extend_from_slice(arguments);
            continuation.arguments.clear();
            continuation.arguments.extend(
                arguments
                    .iter()
                    .copied()
                    .map(native_parts)
                    .map(|(payload, _)| payload),
            );
        }
        let initialize_slots = continuation.native_slots.len() != code.direct_slot_count
            || continuation.native_tags.len() != code.direct_slot_count;
        let mut slots = std::mem::take(&mut continuation.native_slots);
        let mut tags = std::mem::take(&mut continuation.native_tags);
        if continuation.native_dirty.len() != code.direct_slot_count {
            continuation.native_dirty.clear();
            continuation.native_dirty.resize(code.direct_slot_count, 0);
        }
        if continuation.native_local_sources.len() != code.local_count {
            continuation.native_local_sources.clear();
            continuation
                .native_local_sources
                .resize(code.local_count, usize::MAX);
        }
        if initialize_slots {
            slots.resize(code.direct_slot_count, 0.0);
            tags.resize(code.direct_slot_count, TAG_UNDEFINED);
            for (index, value) in continuation.spills.iter().copied().enumerate() {
                let Some(value) = value else { continue };
                let Some(slot) = slots.get_mut(index) else {
                    continue;
                };
                let (payload, tag) = self.native_parts(value);
                *slot = payload;
                tags[index] = tag;
            }
            for (index, value) in continuation.locals.iter().copied().enumerate() {
                let Some(value) = value else { continue };
                if index >= code.local_count {
                    break;
                }
                let slot = code.local_slot_base + index;
                let (payload, tag) = self.native_parts(value);
                slots[slot] = payload;
                tags[slot] = tag;
            }
        }
        if initialize_slots || arguments_changed {
            for (index, value) in arguments
                .iter()
                .copied()
                .take(usize::from(code.arity))
                .enumerate()
            {
                tags[code.argument_tag_base + index] = self.native_parts(value).1;
            }
        }
        let fail = |reason: &str, state: u32, tags: &[u8]| {
            if std::env::var("RUSTYDREAM_TRACE_PROCEDURES")
                .ok()
                .is_some_and(|configured| {
                    configured
                        .split(',')
                        .any(|candidate| candidate.trim() == procedure.to_string())
                })
            {
                eprintln!(
                    "NATIVE_FULL_FAILURE procedure={procedure} state={state} reason={reason} tags={tags:?}"
                );
            }
            NativePoll::NotCompiled
        };
        loop {
            let Some(_position) = full_runtime_position(code, state) else {
                return fail("invalid dispatch state", state, &tags);
            };
            if code.safepoint_states.contains(&state) && *fuel == 0 {
                snapshot_resident_roots(&mut continuation, code, &slots, &tags);
                continuation.native_slots = slots;
                continuation.native_tags = tags;
                continuation.native_state = Some(state);
                continuation.host_request = None;
                return NativePoll::Yielded(continuation);
            }
            let executed_state = state;
            let status = unsafe {
                (code.function)(
                    continuation.arguments.as_ptr(),
                    &mut state,
                    slots.as_mut_ptr(),
                    tags.as_mut_ptr(),
                    fuel,
                    &mut result,
                    continuation.native_dirty.as_mut_ptr(),
                    continuation.native_local_sources.as_mut_ptr(),
                    runtime_context,
                    runtime_helpers.map_or(0, |helpers| helpers.as_ptr() as usize),
                    code.runtime_sites.as_ptr(),
                )
            };
            if matches!(status, 1 | 4) {
                for &index in &code.direct_spills {
                    // Native SSA slots are authoritative while the generated
                    // procedure is running. Materialize defined slots once at
                    // a real host/yield boundary; per-instruction dirty stores
                    // merely duplicated this information in the hot path.
                    if tags[index] == TAG_UNDEFINED {
                        continue;
                    }
                    let Some(value) = native_from_parts(slots[index], tags[index]) else {
                        return fail("batched direct spill tag invalid", state, &tags);
                    };
                    if continuation.spills.len() <= index {
                        continuation.spills.resize(index + 1, None);
                    }
                    continuation.spills[index] = Some(value);
                    if !continuation.dirty_spills.contains(&index) {
                        continuation.dirty_spills.push(index);
                    }
                }
                for &local in &code.direct_locals {
                    let slot = code.local_slot_base + local;
                    if continuation.native_dirty[slot] == 0 {
                        continue;
                    }
                    continuation.native_dirty[slot] = 0;
                    let Some(value) = native_from_parts(slots[slot], tags[slot]) else {
                        return fail("batched direct local tag invalid", state, &tags);
                    };
                    if continuation.locals.len() <= local {
                        continuation.locals.resize(local + 1, None);
                    }
                    continuation.locals[local] = Some(value);
                    if !continuation
                        .dirty_locals
                        .iter()
                        .any(|(dirty, _)| *dirty == local)
                    {
                        continuation
                            .dirty_locals
                            .push((local, continuation.native_local_sources[local]));
                    }
                }
            }
            match status {
                1 => {
                    snapshot_resident_roots(&mut continuation, code, &slots, &tags);
                    continuation.native_slots = slots;
                    continuation.native_tags = tags;
                    continuation.native_state = Some(state);
                    continuation.host_request = None;
                    if let Some(position) = full_runtime_position(code, state) {
                        match position {
                            FullStatePosition::Instruction { block, instruction } => {
                                continuation.block = Some(block);
                                continuation.instruction = instruction;
                            }
                            FullStatePosition::Terminator { block } => {
                                continuation.block = Some(block);
                                continuation.instruction = 0;
                            }
                        }
                    }
                    return NativePoll::Yielded(continuation);
                }
                6 => {
                    if code.safepoint_states.contains(&executed_state) {
                        *fuel -= 1;
                    }
                    let Some(result_index) = code.direct_results.get(&executed_state).copied()
                    else {
                        return fail("direct result metadata missing", executed_state, &tags);
                    };
                    let Some(value) = native_from_parts(slots[result_index], tags[result_index])
                    else {
                        return fail("direct result tag invalid", executed_state, &tags);
                    };
                    continuation.spills.resize(result_index + 1, None);
                    continuation.spills[result_index] = Some(value);
                    if !continuation.dirty_spills.contains(&result_index) {
                        continuation.dirty_spills.push(result_index);
                    }
                    continuation.native_state = Some(state);
                    continuation.host_request = None;
                }
                7 => {
                    if let Some(transfers) = code.edge_transfers.get(&(executed_state, state)) {
                        let values = transfers
                            .iter()
                            .map(|(_, source)| {
                                native_from_parts(slots[*source], tags[*source]).ok_or(())
                            })
                            .collect::<Result<Vec<_>, _>>();
                        let Ok(values) = values else {
                            return fail("edge transfer tag invalid", executed_state, &tags);
                        };
                        for ((target, _), value) in transfers.iter().zip(values) {
                            let (payload, tag) = self.native_parts(value);
                            slots[*target] = payload;
                            tags[*target] = tag;
                            continuation.spills.resize(*target + 1, None);
                            continuation.spills[*target] = Some(value);
                            if !continuation.dirty_spills.contains(target) {
                                continuation.dirty_spills.push(*target);
                            }
                        }
                    }
                    continuation.native_state = Some(state);
                    continuation.host_request = None;
                }
                8 => {
                    if let Some(result_index) = code.direct_returns.get(&state).copied()
                        && let Some(value) =
                            native_from_parts(slots[result_index], tags[result_index])
                    {
                        return NativePoll::Complete(value);
                    }
                    // A block parameter may deliberately remain canonical
                    // when its predecessor carried a host-only value. Finish
                    // that return through the exact terminator boundary
                    // instead of treating an undefined packed tag as a lost
                    // native state.
                    let Some(FullStatePosition::Terminator { block }) =
                        full_runtime_position(code, state)
                    else {
                        return fail("return metadata missing", state, &tags);
                    };
                    continuation.block = Some(block);
                    continuation.instruction = 0;
                    continuation.native_state = Some(state);
                    continuation.host_request = Some(NativeHostRequest {
                        block,
                        instruction: 0,
                        terminator: true,
                    });
                    snapshot_resident_roots(&mut continuation, code, &slots, &tags);
                    continuation.native_slots = slots;
                    continuation.native_tags = tags;
                    return NativePoll::HostRequest(continuation);
                }
                10 => {
                    return NativePoll::CompleteImplicitReturn;
                }
                9 => {
                    if code.safepoint_states.contains(&executed_state) {
                        *fuel -= 1;
                    }
                    let Some((local, source)) =
                        code.direct_local_stores.get(&executed_state).copied()
                    else {
                        return fail("direct local store metadata missing", executed_state, &tags);
                    };
                    let slot = code.local_slot_base + local;
                    let Some(value) = native_from_parts(slots[slot], tags[slot]) else {
                        return fail("direct local store tag invalid", executed_state, &tags);
                    };
                    if continuation.locals.len() <= local {
                        continuation.locals.resize(local + 1, None);
                    }
                    continuation.locals[local] = Some(value);
                    if !continuation.dirty_locals.contains(&(local, source)) {
                        continuation.dirty_locals.push((local, source));
                    }
                    continuation.native_state = Some(state);
                    continuation.host_request = None;
                }
                4 => {
                    let Some(position) = full_runtime_position(code, state) else {
                        return fail("host boundary state invalid", state, &tags);
                    };
                    let (block, instruction, terminator) = match position {
                        FullStatePosition::Instruction { block, instruction } => {
                            (block, instruction, false)
                        }
                        FullStatePosition::Terminator { block } => (block, 0, true),
                    };
                    continuation.block = Some(block);
                    continuation.instruction = instruction;
                    continuation.native_state = Some(state);
                    continuation.host_request = Some(NativeHostRequest {
                        block,
                        instruction,
                        terminator,
                    });
                    snapshot_resident_roots(&mut continuation, code, &slots, &tags);
                    continuation.native_slots = slots;
                    continuation.native_tags = tags;
                    return NativePoll::HostRequest(continuation);
                }
                _ => return fail("machine status invalid", executed_state, &tags),
            }
        }
    }

    /// Materialize a full native continuation at an exact verified MIR
    /// position. This is used for spawned block bodies, exception handlers,
    /// restored fibers, and a fail-closed handoff from legacy tiers.
    pub fn begin_full_continuation(
        &self,
        procedure: u32,
        arguments: &[NativeValue],
        block: u32,
        instruction: usize,
        terminator: bool,
    ) -> Option<NativeContinuation> {
        let code = self.full_resumable.get(&procedure)?;
        if arguments.len() < usize::from(code.arity) {
            return None;
        }
        let position = if terminator {
            FullStatePosition::Terminator { block }
        } else {
            FullStatePosition::Instruction { block, instruction }
        };
        let state = code
            .runtime_sites
            .iter()
            .enumerate()
            .find_map(|(state, candidate)| {
                (candidate.position() == Some(position)).then_some(state as u32)
            })?;
        Some(NativeContinuation {
            procedure,
            tagged_arguments: arguments.to_vec(),
            arguments: arguments
                .iter()
                .copied()
                .map(native_parts)
                .map(|(payload, _)| payload)
                .collect(),
            block: Some(block),
            instruction,
            native_state: Some(state),
            host_request: None,
            spills: Vec::new(),
            locals: Vec::new(),
            native_slots: Vec::new(),
            native_tags: Vec::new(),
            native_dirty: Vec::new(),
            native_local_sources: Vec::new(),
            dirty_spills: Vec::new(),
            dirty_locals: Vec::new(),
            resident_roots: Vec::new(),
        })
    }

    /// Commit the result of the current instruction host request and advance
    /// to its unique sequential successor without reconstructing a MIR
    /// program counter. `None` is valid only for result-less instructions.
    pub fn complete_full_instruction(
        &self,
        mut continuation: NativeContinuation,
        result: Option<NativeValue>,
    ) -> Option<NativeContinuation> {
        let code = self.full_resumable.get(&continuation.procedure)?;
        let state = continuation.native_state?;
        let request = continuation.host_request?;
        if request.terminator
            || full_runtime_position(code, state)
                != Some(FullStatePosition::Instruction {
                    block: request.block,
                    instruction: request.instruction,
                })
        {
            return None;
        }
        match (
            code.instruction_results
                .get(state as usize)
                .copied()
                .flatten(),
            result,
        ) {
            (Some(index), Some(value)) => {
                continuation.spills.resize(index + 1, None);
                continuation.spills[index] = Some(value);
                if !continuation.dirty_spills.contains(&index) {
                    // Direct runtime helpers do not materialize the canonical
                    // ECS value immediately. Preserve the sparse result until
                    // the next true semantic boundary (or scheduler yield).
                    continuation.dirty_spills.push(index);
                }
                if index < continuation.native_slots.len() && index < continuation.native_tags.len()
                {
                    let (payload, tag) = self.native_parts(value);
                    continuation.native_slots[index] = payload;
                    continuation.native_tags[index] = tag;
                }
            }
            (None, None) => {}
            _ => return None,
        }
        let successor = code
            .sequential_successors
            .get(state as usize)
            .copied()
            .flatten()?;
        let position = full_runtime_position(code, successor)?;
        let (block, instruction) = match position {
            FullStatePosition::Instruction { block, instruction } => (block, instruction),
            FullStatePosition::Terminator { block } => (block, 0),
        };
        continuation.block = Some(block);
        continuation.instruction = instruction;
        continuation.native_state = Some(successor);
        continuation.host_request = code
            .host_requests
            .get(successor as usize)
            .copied()
            .flatten();
        Some(continuation)
    }

    /// Commit a canonical terminator transfer to a verified block entry.
    /// Block-parameter values are supplied by their SSA ids so exception,
    /// branch, spawn, and opaque OpenDream edges preserve the verifier's exact
    /// value mapping.
    pub fn complete_full_terminator(
        &self,
        mut continuation: NativeContinuation,
        target_block: u32,
        incoming: &[(u32, NativeValue)],
    ) -> Option<NativeContinuation> {
        let code = self.full_resumable.get(&continuation.procedure)?;
        let state = continuation.native_state?;
        let request = continuation.host_request?;
        if !request.terminator
            || full_runtime_position(code, state)
                != Some(FullStatePosition::Terminator {
                    block: request.block,
                })
        {
            return None;
        }
        for &(value, native) in incoming {
            let index = value as usize;
            continuation.spills.resize(index + 1, None);
            continuation.spills[index] = Some(native);
            if index < continuation.native_slots.len() && index < continuation.native_tags.len() {
                let (payload, tag) = self.native_parts(native);
                continuation.native_slots[index] = payload;
                continuation.native_tags[index] = tag;
            }
        }
        let successor = *code.block_entry_states.get(&target_block)?;
        continuation.block = Some(target_block);
        continuation.instruction = 0;
        continuation.native_state = Some(successor);
        continuation.host_request = code
            .host_requests
            .get(successor as usize)
            .copied()
            .flatten();
        Some(continuation)
    }

    /// Sparse VM inputs consumed by one native interval. The interpreter can
    /// leave every other entity/list/string value in its canonical frame and
    /// avoid repeatedly marshalling the complete SSA environment.
    pub fn region_input_requirements(
        &self,
        procedure: u32,
        block: u32,
        instruction: usize,
    ) -> Option<(usize, &[usize], &[usize], &[usize])> {
        let code = self.regions.get(&(procedure, block, instruction))?;
        Some((
            code.fuel_cost,
            &code.required_arguments,
            &code.required_frame_spills,
            &code.required_locals,
        ))
    }

    fn poll_resumable(
        &self,
        code: &ResumableCode,
        procedure: u32,
        arguments: &[f64],
        tagged_arguments: &[NativeValue],
        continuation: Option<NativeContinuation>,
        fuel: &mut usize,
    ) -> NativePoll {
        if usize::from(code.arity) != arguments.len() {
            return NativePoll::NotCompiled;
        }
        if code.fuel_cost > 0 {
            if *fuel < code.fuel_cost {
                return NativePoll::NotCompiled;
            }
            *fuel -= code.fuel_cost;
        }
        let mut state = continuation
            .as_ref()
            .and_then(|value| value.native_state.or(value.block))
            .unwrap_or(code.entry_state);
        let mut slots = vec![0.0; code.slot_count];
        let mut tags = vec![TAG_UNDEFINED; code.slot_count];
        if let Some(base) = code.argument_tag_base {
            for (index, value) in tagged_arguments.iter().copied().enumerate() {
                if let Some(tag) = tags.get_mut(base + index) {
                    *tag = self.native_parts(value).1;
                }
            }
        }
        if let Some(continuation) = &continuation {
            for ((slot, tag), value) in slots.iter_mut().zip(&mut tags).zip(&continuation.spills) {
                if let Some(value) = value {
                    (*slot, *tag) = self.native_parts(*value);
                }
            }
            if let Some(base) = code.local_slot_base {
                for (index, value) in continuation.locals.iter().enumerate() {
                    let Some(value) = value else {
                        continue;
                    };
                    if let Some(slot) = slots.get_mut(base + index) {
                        (*slot, tags[base + index]) = self.native_parts(*value);
                    }
                }
            }
        }
        let make_spills = |state: u32, slots: &[f64], tags: &[u8], valid: Option<&[usize]>| {
            // Re-entry intervals extend an existing MIR frame. Keep sparse
            // live-ins intact and overwrite only values defined by this
            // interval so a later deoptimization can reconstruct the exact
            // SSA environment, including nonnumeric values.
            let mut spills = continuation
                .as_ref()
                .map(|continuation| continuation.spills.clone())
                .unwrap_or_default();
            spills.resize(slots.len(), None);
            let valid = valid.or_else(|| code.valid_spills_by_state.get(&state).map(Vec::as_slice));
            for index in valid.into_iter().flatten().copied() {
                let Some(slot) = slots.get(index) else {
                    return NativePoll::NotCompiled;
                };
                // Older fully-numeric CFG/entry regions do not need to emit
                // tags for their statically numeric slots. Dynamic re-entry
                // regions always write a tag for every result they define.
                spills[index] = if tags[index] == TAG_UNDEFINED {
                    Some(NativeValue::Number(*slot))
                } else {
                    native_from_parts(*slot, tags[index])
                };
            }
            let locals = if let Some(base) = code.local_slot_base {
                (0..usize::from(code.local_count))
                    .map(|index| {
                        slots.get(base + index).copied().and_then(|payload| {
                            let valid = continuation
                                .as_ref()
                                .and_then(|continuation| continuation.locals.get(index))
                                .is_some_and(Option::is_some)
                                || code.written_locals.contains(&index);
                            valid
                                .then(|| native_from_parts(payload, tags[base + index]))
                                .flatten()
                        })
                    })
                    .collect()
            } else {
                Vec::new()
            };
            NativePoll::Yielded(NativeContinuation {
                procedure,
                tagged_arguments: tagged_arguments.to_vec(),
                arguments: arguments.to_vec(),
                block: Some(state),
                instruction: 0,
                native_state: Some(state),
                host_request: None,
                spills,
                locals,
                native_slots: Vec::new(),
                native_tags: Vec::new(),
                native_dirty: Vec::new(),
                native_local_sources: Vec::new(),
                dirty_spills: Vec::new(),
                dirty_locals: Vec::new(),
                resident_roots: Vec::new(),
            })
        };
        let mut result = 0.0;
        let status = unsafe {
            (code.function)(
                arguments.as_ptr(),
                &mut state,
                slots.as_mut_ptr(),
                tags.as_mut_ptr(),
                fuel,
                &mut result,
            )
        };
        match status {
            0 => NativePoll::Complete(match code.return_kind {
                ReturnKind::Null => NativeValue::Null,
                ReturnKind::Number => NativeValue::Number(result),
                _ => return NativePoll::NotCompiled,
            }),
            1 => make_spills(state, &slots, &tags, None),
            2 if code.deopt_instruction.is_some() => {
                match make_spills(state, &slots, &tags, None) {
                    NativePoll::Yielded(mut continuation) => {
                        continuation.instruction = code.deopt_instruction.unwrap_or(0);
                        NativePoll::Deoptimized(continuation)
                    }
                    other => other,
                }
            }
            3 if code.guard_deopt_instruction.is_some() => {
                match make_spills(state, &slots, &tags, Some(&code.guard_valid_spills)) {
                    NativePoll::Yielded(mut continuation) => {
                        continuation.instruction = code.guard_deopt_instruction.unwrap_or(0);
                        NativePoll::Deoptimized(continuation)
                    }
                    other => other,
                }
            }
            4 if code.host_request_instruction.is_some() => {
                match make_spills(state, &slots, &tags, None) {
                    NativePoll::Yielded(mut continuation) => {
                        continuation.instruction = code.host_request_instruction.unwrap_or(0);
                        continuation.host_request = Some(NativeHostRequest {
                            block: state,
                            instruction: continuation.instruction,
                            terminator: false,
                        });
                        NativePoll::HostRequest(continuation)
                    }
                    other => other,
                }
            }
            _ => NativePoll::NotCompiled,
        }
    }

    pub fn compiled_count(&self) -> usize {
        self.stats.compiled
    }

    /// Number of instruction and terminator resume states assigned to the
    /// complete native procedure state machines.
    pub fn full_state_count(&self) -> usize {
        self.full_state_count
    }

    /// Lazily install the ordinary tagged ABI for a live scalar acyclic
    /// procedure. The compact full-native entry remains available for root
    /// diagnostics and fail-closed execution, while synchronous callers can
    /// use the platform stack after this first-use promotion.
    pub fn promote_atomic_procedure(&mut self, procedure: &Procedure) -> Result<bool, JitError> {
        if self.functions.contains_key(&procedure.id)
            || self.atomic_rejected.contains(&procedure.id)
        {
            return Ok(false);
        }
        if !self
            .procedure_effects
            .get(&procedure.id)
            .is_some_and(|effects| lazy_atomic_candidate(procedure, *effects))
        {
            self.atomic_rejected.insert(procedure.id);
            return Ok(false);
        }
        let Some((function_id, return_kind)) = compile_acyclic_cfg(&mut self.module, procedure)?
        else {
            self.atomic_rejected.insert(procedure.id);
            return Ok(false);
        };
        self.module.finalize_definitions()?;
        let pointer = self.module.get_finalized_function(function_id);
        let callable: NumericFn = unsafe { std::mem::transmute(pointer) };
        self.functions.insert(
            procedure.id,
            (procedure.argument_count, callable, return_kind, Some(1)),
        );
        self.stats.compiled += 1;
        self.stats.atomic_compiled += 1;
        Ok(true)
    }

    pub fn promote_ordinary_effectful_procedure(
        &mut self,
        procedure: &Procedure,
    ) -> Result<bool, JitError> {
        if !has_ordinary_effect(procedure) {
            self.ordinary_effectful_rejected.insert(procedure.id);
            return Ok(false);
        }
        if procedure.blocks.iter().any(|block| {
            block
                .instructions
                .iter()
                .any(|instruction| matches!(instruction.operation, Operation::Call { .. }))
        }) {
            self.ordinary_effectful_rejected.insert(procedure.id);
            return Ok(false);
        }
        Ok(self.promote_ordinary_effectful_group(&[procedure])? != 0)
    }

    /// Declare a closed static call graph before defining any body. This is
    /// the same two-phase ordering required for recursive SCCs and lets every
    /// ordinary call use the platform ABI without an ECS `ExecutionFrame`.
    pub fn promote_ordinary_effectful_group(
        &mut self,
        procedures: &[&Procedure],
    ) -> Result<usize, JitError> {
        let pending = procedures
            .iter()
            .copied()
            .filter(|procedure| !self.ordinary_effectful.contains_key(&procedure.id))
            .collect::<Vec<_>>();
        if pending.is_empty() {
            return Ok(0);
        }
        if pending.iter().any(|procedure| {
            !self
                .procedure_effects
                .get(&procedure.id)
                .is_some_and(|effects| ordinary_effectful_candidate(procedure, *effects))
        }) {
            self.ordinary_effectful_rejected
                .extend(pending.iter().map(|procedure| procedure.id));
            return Ok(0);
        }
        let mut ids = BTreeMap::new();
        for procedure in procedures {
            let id = self.ordinary_module.declare_function(
                &format!("dm_effect_proc_{}", procedure.id),
                Linkage::Local,
                &ordinary_effectful_signature(&self.ordinary_module),
            )?;
            ids.insert(procedure.id, id);
        }
        let mut defined = Vec::new();
        for procedure in pending {
            let Some((
                function_id,
                value_slot_count,
                slot_count,
                local_slot_base,
                local_count,
                argument_slot_base,
                resume_states,
            )) = compile_ordinary_effectful(
                &mut self.ordinary_module,
                procedure,
                ids[&procedure.id],
                &ids,
            )?
            else {
                self.ordinary_effectful_rejected
                    .extend(procedures.iter().map(|procedure| procedure.id));
                return Ok(0);
            };
            defined.push((
                procedure,
                function_id,
                value_slot_count,
                slot_count,
                local_slot_base,
                local_count,
                argument_slot_base,
                resume_states,
            ));
        }
        self.ordinary_module.finalize_definitions()?;
        for (
            procedure,
            function_id,
            value_slot_count,
            slot_count,
            local_slot_base,
            local_count,
            argument_slot_base,
            resume_states,
        ) in &defined
        {
            let pointer = self.ordinary_module.get_finalized_function(*function_id);
            let callable: OrdinaryEffectfulFn = unsafe { std::mem::transmute(pointer) };
            self.ordinary_effectful.insert(
                procedure.id,
                OrdinaryEffectfulCode {
                    arity: procedure.argument_count,
                    function: callable,
                    value_slot_count: *value_slot_count,
                    slot_count: *slot_count,
                    local_slot_base: *local_slot_base,
                    local_count: *local_count,
                    argument_slot_base: *argument_slot_base,
                    resume_states: resume_states.clone(),
                },
            );
        }
        Ok(defined.len())
    }

    pub fn ordinary_effectful_decided(&self, procedure: u32) -> bool {
        self.ordinary_effectful.contains_key(&procedure)
            || self.ordinary_effectful_rejected.contains(&procedure)
    }

    pub fn has_ordinary_effectful(&self, procedure: u32) -> bool {
        self.ordinary_effectful.contains_key(&procedure)
    }

    pub fn poll_ordinary_effectful(
        &self,
        procedure: u32,
        arguments: &[NativeValue],
        runtime_context: *mut std::ffi::c_void,
        runtime_helpers: &[NativeRuntimeHelper; NATIVE_RUNTIME_HELPER_COUNT],
        fuel: &mut usize,
    ) -> NativePoll {
        self.poll_ordinary_effectful_impl(
            procedure,
            arguments,
            runtime_context,
            runtime_helpers,
            fuel,
            None,
        )
    }

    pub fn resume_ordinary_effectful(
        &self,
        procedure: u32,
        arguments: &[NativeValue],
        block: u32,
        instruction: Option<usize>,
        spills: &[Option<NativeValue>],
        locals: &[NativeValue],
        runtime_context: *mut std::ffi::c_void,
        runtime_helpers: &[NativeRuntimeHelper; NATIVE_RUNTIME_HELPER_COUNT],
        fuel: &mut usize,
    ) -> NativePoll {
        self.poll_ordinary_effectful_impl(
            procedure,
            arguments,
            runtime_context,
            runtime_helpers,
            fuel,
            Some(((block, instruction), spills, locals)),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn poll_ordinary_effectful_impl(
        &self,
        procedure: u32,
        arguments: &[NativeValue],
        runtime_context: *mut std::ffi::c_void,
        runtime_helpers: &[NativeRuntimeHelper; NATIVE_RUNTIME_HELPER_COUNT],
        fuel: &mut usize,
        resume: Option<((u32, Option<usize>), &[Option<NativeValue>], &[NativeValue])>,
    ) -> NativePoll {
        let Some(code) = self.ordinary_effectful.get(&procedure) else {
            return NativePoll::NotCompiled;
        };
        if arguments.len() < usize::from(code.arity) {
            return NativePoll::NotCompiled;
        }
        let parts = arguments
            .iter()
            .copied()
            .take(usize::from(code.arity))
            .map(native_parts)
            .collect::<Vec<_>>();
        let payloads = parts
            .iter()
            .map(|(payload, _)| *payload)
            .collect::<Vec<_>>();
        let tags = parts.iter().map(|(_, tag)| *tag).collect::<Vec<_>>();
        let mut result = 0.0;
        let mut result_tag = TAG_UNDEFINED;
        let (resume_state, resume_payloads, resume_tags) =
            if let Some((position, spills, locals)) = resume {
                let Some(&state) = code.resume_states.get(&position) else {
                    return NativePoll::NotCompiled;
                };
                let mut payloads = vec![0.0; code.slot_count];
                let mut tags = vec![TAG_UNDEFINED; code.slot_count];
                for (index, value) in spills
                    .iter()
                    .copied()
                    .enumerate()
                    .take(code.value_slot_count)
                {
                    let Some(value) = value else { continue };
                    let (payload, tag) = native_parts(value);
                    payloads[index] = payload;
                    tags[index] = tag;
                }
                for (local, value) in locals.iter().copied().enumerate().take(code.local_count) {
                    let (payload, tag) = native_parts(value);
                    payloads[code.local_slot_base + local] = payload;
                    tags[code.local_slot_base + local] = tag;
                }
                for (argument, value) in arguments
                    .iter()
                    .copied()
                    .enumerate()
                    .take(usize::from(code.arity))
                {
                    let (payload, tag) = native_parts(value);
                    payloads[code.argument_slot_base + argument] = payload;
                    tags[code.argument_slot_base + argument] = tag;
                }
                (state, payloads, tags)
            } else {
                (0, Vec::new(), Vec::new())
            };
        let status = unsafe {
            (code.function)(
                runtime_context,
                runtime_helpers.as_ptr(),
                payloads.as_ptr(),
                tags.as_ptr(),
                &mut result,
                &mut result_tag,
                fuel,
                u8::from(resume_state == 0),
                resume_state,
                resume_payloads.as_ptr(),
                resume_tags.as_ptr(),
            )
        };
        if status != 0 {
            return NativePoll::NotCompiled;
        }
        decode_native_value(result, result_tag)
            .map(NativePoll::Complete)
            .unwrap_or(NativePoll::NotCompiled)
    }

    /// Promote a compact-runtime procedure to its complete generated CFG on
    /// first execution. The eager compiler deliberately bounds startup memory;
    /// this path pays code-generation cost only for oversized procedures that
    /// the program actually reaches. JITModule retains every finalized code
    /// allocation, so existing entry pointers and suspended continuations stay
    /// valid while the procedure entry is atomically replaced in this table.
    pub fn promote_full_procedure(&mut self, procedure: &Procedure) -> Result<bool, JitError> {
        let Some(existing) = self.full_resumable.get(&procedure.id) else {
            return Ok(false);
        };
        if existing.function as usize != full_runtime_site_trampoline as FullResumableFn as usize {
            return Ok(false);
        }
        let states = full_state_layout(procedure);
        let pending = compile_full_resumable_dispatcher(
            &mut self.module,
            procedure,
            &states,
            &self.empty_string_ids,
            true,
        )?;
        let Some(function_id) = pending.function_id else {
            return Ok(false);
        };
        self.module.finalize_definitions()?;
        let pointer = self.module.get_finalized_function(function_id);
        let function: FullResumableFn = unsafe { std::mem::transmute(pointer) };
        let state_count = pending.runtime_sites.len();
        let mut instruction_results = vec![None; state_count];
        for (state, result) in pending.instruction_results {
            instruction_results[state as usize] = result;
        }
        let mut sequential_successors = vec![None; state_count];
        for (state, successor) in pending.sequential_successors {
            sequential_successors[state as usize] = Some(successor);
        }
        let mut host_requests = vec![None; state_count];
        for (state, request) in pending.host_requests {
            host_requests[state as usize] = Some(request);
        }
        let direct_state_count = pending.direct_state_count;
        let promoted = FullResumableCode {
            arity: pending.arity,
            function,
            runtime_sites: pending.runtime_sites,
            block_entry_states: pending.block_entry_states,
            entry_state: pending.entry_state,
            instruction_results,
            sequential_successors,
            direct_results: pending.direct_results,
            direct_returns: pending.direct_returns,
            edge_transfers: pending.edge_transfers,
            resolved_enumerators: pending.resolved_enumerators,
            resolved_dereferences: pending.resolved_dereferences,
            resolved_create_lists: pending.resolved_create_lists,
            resolved_create_objects: pending.resolved_create_objects,
            resolved_initial_fields: pending.resolved_initial_fields,
            resolved_associative_lists: pending.resolved_associative_lists,
            resolved_reference_stores: pending.resolved_reference_stores,
            resolved_reference_appends: pending.resolved_reference_appends,
            resolved_global_vars: pending.resolved_global_vars,
            resolved_picks: pending.resolved_picks,
            resolved_index_dereferences: pending.resolved_index_dereferences,
            resolved_local_loads: pending.resolved_local_loads,
            resolved_local_stores: pending.resolved_local_stores,
            direct_argument_sources: pending.direct_argument_sources,
            direct_return_value_sources: pending.direct_return_value_sources,
            direct_local_stores: pending.direct_local_stores,
            direct_local_sources: pending.direct_local_sources,
            direct_spills: pending.direct_spills,
            direct_locals: pending.direct_locals,
            resident_root_slots: pending.resident_root_slots,
            safepoint_states: pending.safepoint_states,
            host_requests,
            direct_slot_count: pending.direct_slot_count,
            argument_tag_base: pending.argument_tag_base,
            local_slot_base: pending.local_slot_base,
            return_value_slot: pending.return_value_slot,
            local_count: pending.local_count,
            direct_state_count,
        };
        self.full_resumable.insert(procedure.id, promoted);
        self.stats.full_direct_states += direct_state_count;
        Ok(true)
    }

    pub fn full_direct_argument_source(&self, procedure: u32, result: usize) -> Option<usize> {
        self.full_resumable
            .get(&procedure)?
            .direct_argument_sources
            .get(&result)
            .copied()
    }

    pub fn full_direct_local_source(&self, procedure: u32, result: usize) -> Option<usize> {
        self.full_resumable
            .get(&procedure)?
            .direct_local_sources
            .get(&result)
            .copied()
    }

    pub fn full_direct_return_value_source(
        &self,
        procedure: u32,
        block: u32,
        result: usize,
    ) -> bool {
        self.full_resumable
            .get(&procedure)
            .is_some_and(|code| code.direct_return_value_sources.contains(&(block, result)))
    }

    /// Refresh the tagged mirror of DM's implicit return (`.`) register. The
    /// reserved slot is outside the procedure's SSA range, so it persists
    /// across native traces without becoming part of ECS spill reconstruction.
    pub fn synchronize_full_return_value(
        &self,
        continuation: &mut NativeContinuation,
        value: NativeValue,
    ) -> bool {
        let Some(code) = self.full_resumable.get(&continuation.procedure) else {
            return false;
        };
        continuation.spills.resize(
            continuation.spills.len().max(code.return_value_slot + 1),
            None,
        );
        continuation.spills[code.return_value_slot] = Some(value);
        if continuation.native_slots.len() == code.direct_slot_count
            && continuation.native_tags.len() == code.direct_slot_count
        {
            let (payload, tag) = self.native_parts(value);
            continuation.native_slots[code.return_value_slot] = payload;
            continuation.native_tags[code.return_value_slot] = tag;
        }
        true
    }

    pub fn synchronize_full_locals(
        &self,
        continuation: &mut NativeContinuation,
        locals: &[NativeValue],
    ) -> bool {
        let Some(code) = self.full_resumable.get(&continuation.procedure) else {
            return false;
        };
        continuation.locals.resize(code.local_count, None);
        let slots_ready = continuation.native_slots.len() == code.direct_slot_count
            && continuation.native_tags.len() == code.direct_slot_count;
        for (index, value) in locals.iter().copied().take(code.local_count).enumerate() {
            if continuation.locals[index] == Some(value) {
                continue;
            }
            continuation.locals[index] = Some(value);
            if slots_ready {
                let slot = code.local_slot_base + index;
                let (payload, tag) = self.native_parts(value);
                continuation.native_slots[slot] = payload;
                continuation.native_tags[slot] = tag;
            }
        }
        true
    }

    /// Update one canonical local after a direct runtime helper (for example
    /// an enumerator write) without walking and comparing the complete local
    /// vector at every helper boundary.
    pub fn synchronize_full_local(
        &self,
        continuation: &mut NativeContinuation,
        index: usize,
        value: NativeValue,
    ) -> bool {
        let Some(code) = self.full_resumable.get(&continuation.procedure) else {
            return false;
        };
        if index >= code.local_count {
            return false;
        }
        continuation.locals.resize(code.local_count, None);
        continuation.locals[index] = Some(value);
        if continuation.native_slots.len() == code.direct_slot_count
            && continuation.native_tags.len() == code.direct_slot_count
        {
            let slot = code.local_slot_base + index;
            let (payload, tag) = self.native_parts(value);
            continuation.native_slots[slot] = payload;
            continuation.native_tags[slot] = tag;
        }
        true
    }

    /// Publish one canonical SSA value into a resident native continuation.
    /// `dirty_marker` is normally 1; multi-result producers use 2 so the
    /// immediately following guarded TupleElement can prove it belongs to the
    /// current producer generation before consuming it back to 1.
    pub fn synchronize_full_spill(
        &self,
        continuation: &mut NativeContinuation,
        index: usize,
        value: NativeValue,
        dirty_marker: u8,
    ) -> bool {
        let Some(code) = self.full_resumable.get(&continuation.procedure) else {
            return false;
        };
        if index >= code.argument_tag_base {
            return false;
        }
        continuation.spills.resize(index + 1, None);
        continuation.spills[index] = Some(value);
        if !continuation.dirty_spills.contains(&index) {
            continuation.dirty_spills.push(index);
        }
        if continuation.native_slots.len() == code.direct_slot_count
            && continuation.native_tags.len() == code.direct_slot_count
        {
            let (payload, tag) = self.native_parts(value);
            continuation.native_slots[index] = payload;
            continuation.native_tags[index] = tag;
            if continuation.native_dirty.len() == code.direct_slot_count {
                continuation.native_dirty[index] = dirty_marker;
            }
        }
        true
    }

    /// Read an SSA value directly from a resident dispatcher frame. Host
    /// helpers use this for operands which are live in Cranelift but were not
    /// marked dirty and therefore do not belong in the sparse commit set.
    pub fn full_resident_value(
        &self,
        continuation: &NativeContinuation,
        value: usize,
    ) -> Option<NativeValue> {
        let code = self.full_resumable.get(&continuation.procedure)?;
        (value < code.argument_tag_base).then_some(())?;
        native_from_parts(
            *continuation.native_slots.get(value)?,
            *continuation.native_tags.get(value)?,
        )
    }

    /// Read a procedure local directly from the authoritative native frame.
    /// Full-native runtime intrinsics use this instead of synchronizing the
    /// complete ECS local vector before every reference operation.
    pub fn full_local_value(
        &self,
        continuation: &NativeContinuation,
        local: usize,
    ) -> Option<NativeValue> {
        let code = self.full_resumable.get(&continuation.procedure)?;
        (local < code.local_count).then_some(())?;
        let slot = code.local_slot_base + local;
        native_from_parts(
            *continuation.native_slots.get(slot)?,
            *continuation.native_tags.get(slot)?,
        )
        .or_else(|| continuation.locals.get(local).copied().flatten())
    }

    pub fn full_local_slot_index(&self, procedure: u32, local: usize) -> Option<usize> {
        let code = self.full_resumable.get(&procedure)?;
        (local < code.local_count).then_some(code.local_slot_base + local)
    }

    pub fn full_return_value_slot_index(&self, procedure: u32) -> Option<usize> {
        self.full_resumable
            .get(&procedure)
            .map(|code| code.return_value_slot)
    }

    pub fn full_runtime_position(&self, procedure: u32, state: u32) -> Option<NativeHostRequest> {
        let position = full_runtime_position(self.full_resumable.get(&procedure)?, state)?;
        Some(match position {
            FullStatePosition::Instruction { block, instruction } => NativeHostRequest {
                block,
                instruction,
                terminator: false,
            },
            FullStatePosition::Terminator { block } => NativeHostRequest {
                block,
                instruction: 0,
                terminator: true,
            },
        })
    }

    pub fn full_resolved_enumerator(
        &self,
        procedure: u32,
        state: u32,
    ) -> Option<(u32, Vec<(u8, Option<u32>)>, u32, u32)> {
        let site = self
            .full_resumable
            .get(&procedure)?
            .resolved_enumerators
            .get(&state)?;
        Some((
            site.enumerator,
            site.destinations.clone(),
            site.fallthrough,
            site.target,
        ))
    }

    pub fn full_resolved_dereference(
        &self,
        procedure: u32,
        state: u32,
    ) -> Option<(u8, Option<u32>, u32, Vec<usize>, usize, u32)> {
        let site = self
            .full_resumable
            .get(&procedure)?
            .resolved_dereferences
            .get(&state)?;
        Some((
            site.kind,
            site.payload,
            site.name,
            site.inputs.clone(),
            site.result,
            site.block,
        ))
    }

    pub fn full_resolved_create_list(
        &self,
        procedure: u32,
        state: u32,
    ) -> Option<(Vec<usize>, usize)> {
        let site = self
            .full_resumable
            .get(&procedure)?
            .resolved_create_lists
            .get(&state)?;
        Some((site.inputs.clone(), site.result))
    }

    pub fn full_resolved_create_object(
        &self,
        procedure: u32,
        state: u32,
    ) -> Option<(Vec<usize>, usize, u8, u16)> {
        let site = self
            .full_resumable
            .get(&procedure)?
            .resolved_create_objects
            .get(&state)?;
        Some((
            site.inputs.clone(),
            site.result,
            site.argument_type,
            site.output_count,
        ))
    }

    pub fn full_resolved_initial_field(
        &self,
        procedure: u32,
        state: u32,
    ) -> Option<(Option<usize>, Option<usize>, usize)> {
        let site = self
            .full_resumable
            .get(&procedure)?
            .resolved_initial_fields
            .get(&state)?;
        Some((site.owner, site.name, site.result))
    }

    pub fn full_resolved_associative_list(
        &self,
        procedure: u32,
        state: u32,
    ) -> Option<(Vec<usize>, usize)> {
        let site = self
            .full_resumable
            .get(&procedure)?
            .resolved_associative_lists
            .get(&state)?;
        Some((site.inputs.clone(), site.result))
    }

    pub fn full_resolved_reference_store(
        &self,
        procedure: u32,
        state: u32,
    ) -> Option<(u8, Option<u32>, Vec<usize>)> {
        let site = self
            .full_resumable
            .get(&procedure)?
            .resolved_reference_stores
            .get(&state)?;
        Some((site.kind, site.payload, site.inputs.clone()))
    }

    pub fn full_resolved_reference_append(
        &self,
        procedure: u32,
        state: u32,
    ) -> Option<(u8, Option<u32>, Vec<usize>)> {
        let site = self
            .full_resumable
            .get(&procedure)?
            .resolved_reference_appends
            .get(&state)?;
        Some((site.kind, site.payload, site.inputs.clone()))
    }

    pub fn full_resolved_global_vars(&self, procedure: u32, state: u32) -> Option<usize> {
        self.full_resumable
            .get(&procedure)?
            .resolved_global_vars
            .get(&state)
            .copied()
    }

    pub fn full_resolved_pick(&self, procedure: u32, state: u32) -> Option<(Vec<usize>, usize)> {
        let site = self
            .full_resumable
            .get(&procedure)?
            .resolved_picks
            .get(&state)?;
        Some((site.inputs.clone(), site.result))
    }

    pub fn full_resolved_index_dereference(
        &self,
        procedure: u32,
        state: u32,
    ) -> Option<(Vec<usize>, usize)> {
        let site = self
            .full_resumable
            .get(&procedure)?
            .resolved_index_dereferences
            .get(&state)?;
        Some((site.inputs.clone(), site.result))
    }

    pub fn full_resolved_local_load(&self, procedure: u32, state: u32) -> Option<(usize, usize)> {
        self.full_resumable
            .get(&procedure)?
            .resolved_local_loads
            .get(&state)
            .copied()
    }

    pub fn full_resolved_local_store(&self, procedure: u32, state: u32) -> Option<(usize, usize)> {
        self.full_resumable
            .get(&procedure)?
            .resolved_local_stores
            .get(&state)
            .copied()
    }

    pub fn full_edge_transfer(
        &self,
        procedure: u32,
        state: u32,
        target: u32,
    ) -> Option<Vec<(usize, usize)>> {
        let code = self.full_resumable.get(&procedure)?;
        let target_state = *code.block_entry_states.get(&target)?;
        code.edge_transfers.get(&(state, target_state)).cloned()
    }

    /// Commit a successfully serviced runtime instruction directly into the
    /// resident dispatcher state. Pointers belong to the synchronous native
    /// invocation and are never retained.
    pub unsafe fn complete_runtime_instruction_raw(
        &self,
        procedure: u32,
        state: u32,
        state_pointer: *mut u32,
        dirty_pointer: *mut u8,
        _fuel_pointer: *mut usize,
    ) -> bool {
        let Some(code) = self.full_resumable.get(&procedure) else {
            return false;
        };
        let Some(successor) = code
            .sequential_successors
            .get(state as usize)
            .copied()
            .flatten()
        else {
            return false;
        };
        if let Some(result) = code
            .instruction_results
            .get(state as usize)
            .copied()
            .flatten()
        {
            unsafe { *dirty_pointer.add(result) = 1 };
        }
        unsafe {
            *state_pointer = successor;
        }
        true
    }

    /// Apply a selected MIR edge as a parallel tagged assignment and advance
    /// the resident dispatcher without generating a copy of this machinery in
    /// every compiled procedure.
    pub unsafe fn complete_runtime_terminator_raw(
        &self,
        procedure: u32,
        state: u32,
        target_block: u32,
        slots: *mut f64,
        tags: *mut u8,
        state_pointer: *mut u32,
        dirty_pointer: *mut u8,
    ) -> bool {
        let Some(code) = self.full_resumable.get(&procedure) else {
            return false;
        };
        let Some(&successor) = code.block_entry_states.get(&target_block) else {
            return false;
        };
        let Some(transfers) = code.edge_transfers.get(&(state, successor)) else {
            return false;
        };
        let values = transfers
            .iter()
            .map(|(target, source)| unsafe { (*target, *slots.add(*source), *tags.add(*source)) })
            .collect::<Vec<_>>();
        if values
            .iter()
            .any(|(_, _, tag)| !(TAG_NULL..=TAG_ASSOCIATIVE_LIST).contains(tag))
        {
            return false;
        }
        for (target, payload, tag) in values {
            unsafe {
                *slots.add(target) = payload;
                *tags.add(target) = tag;
                *dirty_pointer.add(target) = 1;
            }
        }
        unsafe { *state_pointer = successor };
        true
    }

    /// Number of verified procedures with a complete native state dispatcher.
    pub fn full_resumable_count(&self) -> usize {
        self.full_resumable.len()
    }

    pub fn stats(&self) -> CompilationStats {
        self.stats.clone()
    }

    pub fn executable_memory_owner(&self) -> &JITModule {
        &self.module
    }
}

fn mark_full_slot_dirty(
    function: &mut FunctionBuilder<'_>,
    dirty_pointer: cranelift_codegen::ir::Value,
    index: usize,
) {
    let dirty = function.ins().iconst(types::I8, 1);
    function.ins().store(
        MemFlags::trusted(),
        dirty,
        dirty_pointer,
        i32::try_from(index).unwrap_or(i32::MAX),
    );
}

fn jump_to_full_successor(
    function: &mut FunctionBuilder<'_>,
    state_blocks: &BTreeMap<u32, cranelift_codegen::ir::Block>,
    dispatch_block: cranelift_codegen::ir::Block,
    state_pointer: cranelift_codegen::ir::Value,
    successor: u32,
) {
    let successor_value = function.ins().iconst(types::I32, i64::from(successor));
    function
        .ins()
        .store(MemFlags::trusted(), successor_value, state_pointer, 0);
    if let Some(&successor_block) = state_blocks.get(&successor) {
        function.ins().jump(successor_block, &[]);
    } else {
        function.ins().jump(dispatch_block, &[successor_value]);
    }
}

#[derive(Clone, Copy)]
enum DirectBulkReferenceSource {
    Null,
    ReturnValue,
    Argument(usize),
    Local(usize),
    Procedure(u32),
}

fn full_resumable_signature(module: &JITModule) -> Signature {
    let mut signature = module.make_signature();
    signature.params.extend(std::iter::repeat_n(
        AbiParam::new(module.target_config().pointer_type()),
        11,
    ));
    signature.returns.push(AbiParam::new(types::I32));
    signature
}

/// Compile the stable ABI entry point for a complete MIR procedure.  Native
/// code is invoked on every entry and resume, validates that the opaque state
/// is initialized, and returns a semantic-boundary status.  State-specific
/// direct lowering is layered onto this dispatcher incrementally; until then
/// Rust services the exact position reported by `positions` and resumes this
/// same function at the successor state.
fn compile_full_resumable_dispatcher(
    module: &mut JITModule,
    procedure: &Procedure,
    states: &BTreeMap<FullStatePosition, u32>,
    empty_string_ids: &BTreeSet<u32>,
    force_direct: bool,
) -> Result<PendingFullResumableCode, JitError> {
    // A local used through an OpenDream reference is not frame-private. A
    // reference opcode can mutate it without an explicit MIR Store(Local), and
    // even a read-only PushNRefs may execute after a nested call has suspended
    // and reconstructed native slots from the canonical frame. Keep every such
    // local canonical. Unescaped scalar locals can remain resident natively.
    let referenced_locals = procedure
        .blocks
        .iter()
        .flat_map(|block| {
            block
                .instructions
                .iter()
                .flat_map(|instruction| match &instruction.operation {
                    Operation::OpenDream { operands, .. } => operands.as_slice(),
                    Operation::PeekReference { reference, .. } => std::slice::from_ref(reference),
                    _ => &[],
                })
                .chain(match &block.terminator {
                    Terminator::OpenDreamBranch { operands, .. } => operands.as_slice(),
                    _ => &[],
                })
        })
        .filter_map(|operand| match operand {
            OpenDreamOperand::Reference {
                kind: 9,
                payload: Some(local),
            } => Some(*local as usize),
            _ => None,
        })
        .collect::<BTreeSet<_>>();
    let mut direct_constants = BTreeMap::<u32, (usize, f64, u8, u32)>::new();
    let mut direct_arguments = BTreeMap::<u32, (usize, usize, u32)>::new();
    let mut direct_return_tuple_loads = BTreeMap::<u32, (usize, u32)>::new();
    let mut direct_bulk_references =
        BTreeMap::<u32, (Vec<(usize, DirectBulkReferenceSource)>, u32)>::new();
    let mut direct_return_tuple_projections = BTreeMap::<u32, (usize, usize, u32)>::new();
    let mut guarded_tuple_projections = BTreeMap::<u32, (usize, u32)>::new();
    let mut direct_terminal_return_value_loads = BTreeMap::<u32, usize>::new();
    let mut direct_local_loads = BTreeMap::<u32, (usize, usize, u32)>::new();
    let mut direct_local_stores = BTreeMap::<u32, (usize, usize, u32)>::new();
    let mut direct_global_loads = BTreeMap::<u32, (usize, u32, u32)>::new();
    let mut direct_global_stores = BTreeMap::<u32, (u32, usize, u32)>::new();
    let mut direct_field_loads = BTreeMap::<u32, (usize, usize, u32, u32)>::new();
    let mut direct_field_stores = BTreeMap::<u32, (usize, usize, u32, u32)>::new();
    let mut direct_index_loads = BTreeMap::<u32, (usize, usize, usize, u32)>::new();
    let mut direct_index_stores = BTreeMap::<u32, (usize, usize, usize, u32)>::new();
    let mut direct_list_contains = BTreeMap::<u32, (usize, usize, usize, u32)>::new();
    let mut direct_list_contains_projections = BTreeMap::<u32, usize>::new();
    let mut direct_lengths = BTreeMap::<u32, (usize, usize, u32)>::new();
    let mut direct_binaries =
        BTreeMap::<u32, (usize, usize, usize, BinaryOperation, u32, bool)>::new();
    let mut direct_unaries = BTreeMap::<u32, (usize, usize, UnaryOperation, u32)>::new();
    let mut direct_jumps = BTreeMap::<u32, (u32, Vec<(usize, usize)>)>::new();
    let mut direct_branches = BTreeMap::<
        u32,
        (
            usize,
            bool,
            u32,
            Vec<(usize, usize)>,
            u32,
            Vec<(usize, usize)>,
        ),
    >::new();
    let runtime_branches =
        BTreeMap::<u32, (u32, Vec<(usize, usize)>, u32, Vec<(usize, usize)>)>::new();
    let mut direct_returns = BTreeMap::<u32, usize>::new();
    let value_slot_count = procedure
        .blocks
        .iter()
        .flat_map(|block| {
            block
                .parameters
                .iter()
                .map(|parameter| parameter.value.0 as usize)
                .chain(
                    block
                        .instructions
                        .iter()
                        .filter_map(|instruction| instruction.result.map(|value| value.0 as usize)),
                )
        })
        .max()
        .map_or(0, |value| value + 1);
    let argument_tag_base = value_slot_count;
    let local_slot_base = argument_tag_base + usize::from(procedure.argument_count);
    let return_value_slot = local_slot_base + usize::from(procedure.local_count);
    let direct_slot_count = (return_value_slot + 1).max(1);
    let mut safepoint_states = BTreeSet::new();
    let entry_block = procedure
        .blocks
        .iter()
        .find(|block| block.id == procedure.entry)
        .expect("verified entry block exists");
    let entry_position = if entry_block.instructions.is_empty() {
        FullStatePosition::Terminator {
            block: procedure.entry.0,
        }
    } else {
        FullStatePosition::Instruction {
            block: procedure.entry.0,
            instruction: 0,
        }
    };
    if let Some(&entry) = states.get(&entry_position) {
        safepoint_states.insert(entry);
    }
    for (block_index, block) in procedure.blocks.iter().enumerate() {
        for (instruction_index, instruction) in block.instructions.iter().enumerate() {
            if matches!(instruction.operation, Operation::Call { .. }) {
                safepoint_states.insert(
                    states[&FullStatePosition::Instruction {
                        block: block.id.0,
                        instruction: instruction_index,
                    }],
                );
            }
        }
        let is_backedge = match &block.terminator {
            Terminator::Jump { target, .. } => procedure
                .blocks
                .iter()
                .position(|candidate| candidate.id == *target)
                .is_some_and(|target| target <= block_index),
            Terminator::Branch {
                when_true,
                when_false,
                ..
            } => [when_true, when_false].into_iter().any(|target| {
                procedure
                    .blocks
                    .iter()
                    .position(|candidate| candidate.id == *target)
                    .is_some_and(|target| target <= block_index)
            }),
            Terminator::OpenDreamBranch {
                fallthrough,
                target,
                ..
            } => [fallthrough, target].into_iter().any(|target| {
                procedure
                    .blocks
                    .iter()
                    .position(|candidate| candidate.id == *target)
                    .is_some_and(|target| target <= block_index)
            }),
            _ => false,
        };
        if is_backedge {
            safepoint_states.insert(states[&FullStatePosition::Terminator { block: block.id.0 }]);
        }
    }
    for block in &procedure.blocks {
        let mut value_types = block
            .parameters
            .iter()
            .map(|parameter| (parameter.value, parameter.ty.clone()))
            .collect::<BTreeMap<_, _>>();
        for (instruction_index, instruction) in block.instructions.iter().enumerate() {
            let state = states[&FullStatePosition::Instruction {
                block: block.id.0,
                instruction: instruction_index,
            }];
            let successor = if instruction_index + 1 < block.instructions.len() {
                states[&FullStatePosition::Instruction {
                    block: block.id.0,
                    instruction: instruction_index + 1,
                }]
            } else {
                states[&FullStatePosition::Terminator { block: block.id.0 }]
            };
            if let Operation::Store {
                place: Place::Local(index),
                value,
            } = &instruction.operation
                && usize::from(*index) < usize::from(procedure.local_count)
                && !referenced_locals.contains(&usize::from(*index))
                && value_types
                    .get(value)
                    .is_some_and(|ty| !matches!(ty, ValueType::Tuple(_)))
            {
                direct_local_stores
                    .insert(state, (usize::from(*index), value.0 as usize, successor));
            }
            if let Operation::Store {
                place: Place::Global(index),
                value,
            } = &instruction.operation
            {
                direct_global_stores.insert(state, (*index, value.0 as usize, successor));
            }
            if let Operation::Store {
                place: Place::Field { object, name },
                value,
            } = &instruction.operation
            {
                direct_field_stores.insert(
                    state,
                    (object.0 as usize, value.0 as usize, *name, successor),
                );
            }
            if let Operation::Store {
                place: Place::Index { collection, key },
                value,
            } = &instruction.operation
            {
                direct_index_stores.insert(
                    state,
                    (
                        collection.0 as usize,
                        key.0 as usize,
                        value.0 as usize,
                        successor,
                    ),
                );
            }
            let Some(result) = instruction.result else {
                continue;
            };
            match &instruction.operation {
                Operation::Constant { value } => {
                    let (payload, tag) = full_constant_parts(value, empty_string_ids);
                    direct_constants.insert(state, (result.0 as usize, payload, tag, successor));
                }
                Operation::Load {
                    place: Place::Argument(index),
                } if usize::from(*index) < usize::from(procedure.argument_count) => {
                    direct_arguments
                        .insert(state, (result.0 as usize, usize::from(*index), successor));
                }
                Operation::Load {
                    place: Place::Local(index),
                } if usize::from(*index) < usize::from(procedure.local_count)
                    && !referenced_locals.contains(&usize::from(*index))
                    && instruction
                        .result_type
                        .as_ref()
                        .is_some_and(|ty| !matches!(ty, ValueType::Tuple(_))) =>
                {
                    direct_local_loads
                        .insert(state, (result.0 as usize, usize::from(*index), successor));
                }
                Operation::Load {
                    place: Place::Global(index),
                } => {
                    direct_global_loads.insert(state, (result.0 as usize, *index, successor));
                }
                Operation::Load {
                    place: Place::Field { object, name },
                } => {
                    direct_field_loads.insert(
                        state,
                        (result.0 as usize, object.0 as usize, *name, successor),
                    );
                }
                Operation::Load {
                    place: Place::Index { collection, key },
                } => {
                    direct_index_loads.insert(
                        state,
                        (
                            result.0 as usize,
                            collection.0 as usize,
                            key.0 as usize,
                            successor,
                        ),
                    );
                }
                Operation::OpenDream {
                    opcode: 0x36,
                    inputs,
                    output_count: 1,
                    ..
                } if inputs.len() == 2 => {
                    direct_list_contains.insert(
                        state,
                        (
                            result.0 as usize,
                            inputs[0].0 as usize,
                            inputs[1].0 as usize,
                            successor,
                        ),
                    );
                    if let Some(projected) =
                        block
                            .instructions
                            .get(instruction_index + 1)
                            .and_then(|projection| match projection.operation {
                                Operation::TupleElement { tuple, index: 0 } if tuple == result => {
                                    projection.result
                                }
                                _ => None,
                            })
                    {
                        direct_list_contains_projections.insert(state, projected.0 as usize);
                    }
                }
                Operation::OpenDream {
                    opcode: 0x06,
                    operands,
                    inputs,
                    output_count: 1,
                } if inputs.is_empty()
                    && operands.iter().any(|operand| {
                        matches!(
                            operand,
                            rustydream_ir::mir::OpenDreamOperand::Reference {
                                kind: 2,
                                payload: None
                            }
                        )
                    })
                    && block
                        .instructions
                        .get(instruction_index + 1)
                        .is_some_and(|next| {
                            matches!(
                                next.operation,
                                Operation::TupleElement { tuple, index: 0 } if tuple == result
                            )
                        }) =>
                {
                    direct_return_tuple_loads.insert(state, (result.0 as usize, successor));
                }
                Operation::OpenDream {
                    opcode: 0x06,
                    operands,
                    inputs,
                    output_count: 1,
                } if inputs.is_empty()
                    && operands.iter().any(|operand| {
                        matches!(
                            operand,
                            rustydream_ir::mir::OpenDreamOperand::Reference {
                                kind: 2,
                                payload: None
                            }
                        )
                    })
                    && instruction_index + 1 == block.instructions.len()
                    && matches!(
                        block.terminator,
                        Terminator::Return { value } if value == result
                    ) =>
                {
                    direct_terminal_return_value_loads.insert(state, result.0 as usize);
                }
                Operation::OpenDream {
                    opcode: 0x87,
                    operands,
                    inputs,
                    output_count,
                } if inputs.is_empty() && usize::from(*output_count) > 0 => {
                    let references = operands
                        .iter()
                        .filter_map(|operand| match operand {
                            OpenDreamOperand::Reference { kind, payload } => {
                                Some((*kind, *payload))
                            }
                            _ => None,
                        })
                        .collect::<Vec<_>>();
                    if references.len() == usize::from(*output_count) {
                        let mut outputs = Vec::with_capacity(references.len());
                        for (index, (kind, payload)) in references.into_iter().enumerate() {
                            let source = match (kind, payload) {
                                (0, _) => Some(DirectBulkReferenceSource::Null),
                                (2, _) => Some(DirectBulkReferenceSource::ReturnValue),
                                (8, Some(argument))
                                    if argument < u32::from(procedure.argument_count) =>
                                {
                                    Some(DirectBulkReferenceSource::Argument(argument as usize))
                                }
                                (9, Some(local))
                                    if local < u32::from(procedure.local_count)
                                        && !referenced_locals.contains(&(local as usize)) =>
                                {
                                    Some(DirectBulkReferenceSource::Local(local as usize))
                                }
                                (11, Some(procedure)) => {
                                    Some(DirectBulkReferenceSource::Procedure(procedure))
                                }
                                _ => None,
                            };
                            let projection = block
                                .instructions
                                .get(instruction_index + 1 + index)
                                .and_then(|projection| match projection.operation {
                                    Operation::TupleElement {
                                        tuple,
                                        index: projection_index,
                                    } if tuple == result
                                        && usize::from(projection_index) == index =>
                                    {
                                        projection.result
                                    }
                                    _ => None,
                                });
                            let (Some(source), Some(projection)) = (source, projection) else {
                                outputs.clear();
                                break;
                            };
                            outputs.push((projection.0 as usize, source));
                        }
                        if outputs.len() == usize::from(*output_count) {
                            direct_bulk_references.insert(state, (outputs, successor));
                        }
                    }
                }
                Operation::TupleElement { tuple, index: 0 }
                    if instruction_index.checked_sub(1).is_some_and(|previous| {
                        matches!(
                            &block.instructions[previous].operation,
                            Operation::OpenDream {
                                opcode: 0x06,
                                operands,
                                inputs,
                                output_count: 1,
                            } if inputs.is_empty()
                                && operands.iter().any(|operand| matches!(
                                    operand,
                                    rustydream_ir::mir::OpenDreamOperand::Reference {
                                        kind: 2,
                                        payload: None
                                    }
                                ))
                                && block.instructions[previous].result == Some(*tuple)
                        )
                    }) =>
                {
                    direct_return_tuple_projections
                        .insert(state, (result.0 as usize, tuple.0 as usize, successor));
                }
                Operation::TupleElement { .. } => {
                    guarded_tuple_projections.insert(state, (result.0 as usize, successor));
                }
                Operation::Binary {
                    operation,
                    lhs,
                    rhs,
                } if direct_binary_lowering_enabled()
                    && !matches!(operation, BinaryOperation::Modulus)
                    && (!matches!(
                        operation,
                        BinaryOperation::Equal | BinaryOperation::NotEqual
                    ) || direct_equality_lowering_enabled()) =>
                {
                    let guarded = matches!(
                        operation,
                        BinaryOperation::Divide
                            | BinaryOperation::Equal
                            | BinaryOperation::NotEqual
                    ) || !matches!(
                        value_types.get(lhs),
                        Some(ValueType::Number | ValueType::Null)
                    ) || !matches!(
                        value_types.get(rhs),
                        Some(ValueType::Number | ValueType::Null)
                    );
                    direct_binaries.insert(
                        state,
                        (
                            result.0 as usize,
                            lhs.0 as usize,
                            rhs.0 as usize,
                            *operation,
                            successor,
                            guarded,
                        ),
                    );
                }
                Operation::Unary { operation, value }
                    if (direct_truth_unary_lowering_enabled()
                        && matches!(
                            operation,
                            UnaryOperation::BooleanNot | UnaryOperation::IsNull
                        ))
                        || (direct_numeric_unary_lowering_enabled()
                            && matches!(
                                operation,
                                UnaryOperation::Negate
                                    | UnaryOperation::BitNot
                                    | UnaryOperation::Abs
                                    | UnaryOperation::Sqrt
                            )) =>
                {
                    direct_unaries.insert(
                        state,
                        (result.0 as usize, value.0 as usize, *operation, successor),
                    );
                }
                Operation::Unary {
                    operation: UnaryOperation::Length,
                    value,
                } => {
                    direct_lengths.insert(state, (result.0 as usize, value.0 as usize, successor));
                }
                _ => {}
            }
            if let Some(result_type) = &instruction.result_type {
                value_types.insert(result, result_type.clone());
            }
        }
        if let Terminator::Jump { target, arguments } = &block.terminator {
            let state = states[&FullStatePosition::Terminator { block: block.id.0 }];
            let target_block = procedure
                .blocks
                .iter()
                .find(|candidate| candidate.id == *target)
                .expect("verified jump target must exist");
            let successor = if target_block.instructions.is_empty() {
                states[&FullStatePosition::Terminator { block: target.0 }]
            } else {
                states[&FullStatePosition::Instruction {
                    block: target.0,
                    instruction: 0,
                }]
            };
            let transfers: Vec<(usize, usize)> = target_block
                .parameters
                .iter()
                .zip(arguments)
                .map(|(parameter, argument)| (parameter.value.0 as usize, argument.0 as usize))
                .collect();
            // Preserve SSA block parameters as a parallel tagged transfer in
            // generated code. Routing parameterized edges through the runtime
            // helper turns every loop iteration into semantic dispatch.
            direct_jumps.insert(state, (successor, transfers));
        }
        if let Terminator::Branch {
            condition,
            when_true,
            true_arguments,
            when_false,
            false_arguments,
        } = &block.terminator
        {
            {
                let target = |target, arguments: &[ValueId]| {
                    let target_block = procedure
                        .blocks
                        .iter()
                        .find(|candidate| candidate.id == target)
                        .expect("verified branch target must exist");
                    let state = if target_block.instructions.is_empty() {
                        states[&FullStatePosition::Terminator { block: target.0 }]
                    } else {
                        states[&FullStatePosition::Instruction {
                            block: target.0,
                            instruction: 0,
                        }]
                    };
                    let transfers: Vec<(usize, usize)> = target_block
                        .parameters
                        .iter()
                        .zip(arguments)
                        .map(|(parameter, argument)| {
                            (parameter.value.0 as usize, argument.0 as usize)
                        })
                        .collect();
                    (state, transfers)
                };
                let (true_state, true_transfers) = target(*when_true, true_arguments);
                let (false_state, false_transfers) = target(*when_false, false_arguments);
                direct_branches.insert(
                    states[&FullStatePosition::Terminator { block: block.id.0 }],
                    (
                        condition.0 as usize,
                        false,
                        true_state,
                        true_transfers,
                        false_state,
                        false_transfers,
                    ),
                );
            }
        }
        if let Terminator::OpenDreamBranch {
            opcode: opcode @ (0x15 | 0x2f),
            inputs,
            fallthrough,
            fallthrough_arguments,
            target,
            target_arguments,
            ..
        } = &block.terminator
            && let Some(condition) = inputs.first()
        {
            let edge = |target: BlockId, arguments: &[ValueId]| {
                let target_block = procedure
                    .blocks
                    .iter()
                    .find(|candidate| candidate.id == target)
                    .expect("verified OpenDream branch target must exist");
                let state = if target_block.instructions.is_empty() {
                    states[&FullStatePosition::Terminator { block: target.0 }]
                } else {
                    states[&FullStatePosition::Instruction {
                        block: target.0,
                        instruction: 0,
                    }]
                };
                let transfers = target_block
                    .parameters
                    .iter()
                    .zip(arguments)
                    .map(|(parameter, argument)| (parameter.value.0 as usize, argument.0 as usize))
                    .collect::<Vec<_>>();
                (state, transfers)
            };
            let (fallthrough_state, fallthrough_transfers) =
                edge(*fallthrough, fallthrough_arguments);
            let (target_state, target_transfers) = edge(*target, target_arguments);
            // 0x2f branches to target on true; 0x15 branches to target on
            // false. Represent both using the dispatcher's ordinary tagged
            // truth branch so neither opcode needs an ECS terminator exit.
            let (true_state, true_transfers, false_state, false_transfers) = if *opcode == 0x2f {
                (
                    target_state,
                    target_transfers,
                    fallthrough_state,
                    fallthrough_transfers,
                )
            } else {
                (
                    fallthrough_state,
                    fallthrough_transfers,
                    target_state,
                    target_transfers,
                )
            };
            direct_branches.insert(
                states[&FullStatePosition::Terminator { block: block.id.0 }],
                (
                    condition.0 as usize,
                    false,
                    true_state,
                    true_transfers,
                    false_state,
                    false_transfers,
                ),
            );
        }
        if let Terminator::OpenDreamBranch {
            condition: Some(condition),
            fallthrough,
            fallthrough_arguments,
            target,
            target_arguments,
            ..
        } = &block.terminator
        {
            let edge = |target: BlockId, arguments: &[ValueId]| {
                let target_block = procedure
                    .blocks
                    .iter()
                    .find(|candidate| candidate.id == target)
                    .expect("verified conditional target must exist");
                let state = if target_block.instructions.is_empty() {
                    states[&FullStatePosition::Terminator { block: target.0 }]
                } else {
                    states[&FullStatePosition::Instruction {
                        block: target.0,
                        instruction: 0,
                    }]
                };
                let transfers = target_block
                    .parameters
                    .iter()
                    .zip(arguments)
                    .map(|(parameter, argument)| (parameter.value.0 as usize, argument.0 as usize))
                    .collect::<Vec<_>>();
                (state, transfers)
            };
            let (true_state, true_transfers) = edge(*target, target_arguments);
            let (false_state, false_transfers) = edge(*fallthrough, fallthrough_arguments);
            direct_branches.insert(
                states[&FullStatePosition::Terminator { block: block.id.0 }],
                (
                    condition.0 as usize,
                    false,
                    true_state,
                    true_transfers,
                    false_state,
                    false_transfers,
                ),
            );
        }
        if let Terminator::OpenDreamBranch {
            opcode: 0x65,
            fallthrough,
            fallthrough_arguments,
            target,
            target_arguments,
            ..
        } = &block.terminator
            && let Some(tested) = target_arguments
                .last()
                .or_else(|| fallthrough_arguments.last())
        {
            let edge = |target: BlockId, arguments: &[ValueId]| {
                let target_block = procedure
                    .blocks
                    .iter()
                    .find(|candidate| candidate.id == target)
                    .expect("verified null branch target must exist");
                let state = if target_block.instructions.is_empty() {
                    states[&FullStatePosition::Terminator { block: target.0 }]
                } else {
                    states[&FullStatePosition::Instruction {
                        block: target.0,
                        instruction: 0,
                    }]
                };
                let transfers = target_block
                    .parameters
                    .iter()
                    .zip(arguments)
                    .map(|(parameter, argument)| (parameter.value.0 as usize, argument.0 as usize))
                    .collect::<Vec<_>>();
                (state, transfers)
            };
            let (true_state, true_transfers) = edge(*target, target_arguments);
            let (false_state, false_transfers) = edge(*fallthrough, fallthrough_arguments);
            direct_branches.insert(
                states[&FullStatePosition::Terminator { block: block.id.0 }],
                (
                    tested.0 as usize,
                    true,
                    true_state,
                    true_transfers,
                    false_state,
                    false_transfers,
                ),
            );
        }
        if let Terminator::Return { value } = &block.terminator {
            direct_returns.insert(
                states[&FullStatePosition::Terminator { block: block.id.0 }],
                value.0 as usize,
            );
        }
    }
    // Resolved helpers receive resident slot ids rather than an MIR location,
    // so every input must be produced by generated code. Canonical-only call
    // and rare-runtime results deliberately retain the typed location helper;
    // treating their undefined mirror as a real value would silently store a
    // bogus null/zero tag.
    let mut resident_values = direct_constants
        .values()
        .map(|(result, _, _, _)| *result)
        .chain(direct_arguments.values().map(|(result, _, _)| *result))
        .chain(
            direct_return_tuple_projections
                .values()
                .map(|(result, _, _)| *result),
        )
        .chain(direct_local_loads.values().map(|(result, _, _)| *result))
        .chain(direct_global_loads.values().map(|(result, _, _)| *result))
        .chain(
            direct_binaries
                .values()
                .map(|(result, _, _, _, _, _)| *result),
        )
        .chain(direct_unaries.values().map(|(result, _, _, _)| *result))
        .chain(procedure.blocks.iter().flat_map(|block| {
            block.instructions.iter().filter_map(|instruction| {
                matches!(instruction.operation, Operation::CreateList { .. })
                    .then_some(instruction.result?.0 as usize)
            })
        }))
        .collect::<BTreeSet<_>>();
    direct_field_loads.retain(|_, (_, object, _, _)| resident_values.contains(object));
    direct_index_loads.retain(|_, (_, collection, key, _)| {
        resident_values.contains(collection) && resident_values.contains(key)
    });
    resident_values.extend(direct_field_loads.values().map(|(result, _, _, _)| *result));
    resident_values.extend(direct_index_loads.values().map(|(result, _, _, _)| *result));
    direct_list_contains.retain(|_, (_, needle, collection, _)| {
        resident_values.contains(needle) && resident_values.contains(collection)
    });
    resident_values.extend(
        direct_list_contains
            .values()
            .map(|(result, _, _, _)| *result),
    );
    direct_lengths.retain(|_, (_, value, _)| resident_values.contains(value));
    resident_values.extend(direct_lengths.values().map(|(result, _, _)| *result));
    direct_global_stores.retain(|_, (_, value, _)| resident_values.contains(value));
    direct_field_stores.retain(|_, (object, value, _, _)| {
        resident_values.contains(object) && resident_values.contains(value)
    });
    direct_index_stores.retain(|_, (collection, key, value, _)| {
        resident_values.contains(collection)
            && resident_values.contains(key)
            && resident_values.contains(value)
    });
    // Local lowering is selected per slot above. Address-exposed locals are
    // excluded individually, so a virtual call or a multi-reference read must
    // not disable unrelated frame-private scalar locals procedure-wide.

    let directly_lower_procedure = force_direct;
    if !directly_lower_procedure {
        direct_constants.clear();
        direct_arguments.clear();
        direct_return_tuple_loads.clear();
        direct_bulk_references.clear();
        guarded_tuple_projections.clear();
        direct_local_loads.clear();
        direct_local_stores.clear();
        direct_global_loads.clear();
        direct_global_stores.clear();
        direct_field_loads.clear();
        direct_field_stores.clear();
        direct_index_loads.clear();
        direct_index_stores.clear();
        direct_list_contains.clear();
        direct_list_contains_projections.clear();
        direct_lengths.clear();
        direct_binaries.clear();
        direct_unaries.clear();
        direct_jumps.clear();
        direct_branches.clear();
    }

    // Parameter-carrying edges stay in generated code. The parallel-copy
    // lowering snapshots payload/tag pairs before committing destinations and
    // guards transport tags; opaque host-only values fail closed before any
    // write. List/entity identities are stable native handles and remain
    // rooted by the continuation slot map at genuine scheduler safepoints.
    let mut lowered_states = direct_constants
        .keys()
        .chain(direct_arguments.keys())
        .chain(direct_return_tuple_loads.keys())
        .chain(direct_bulk_references.keys())
        .chain(direct_return_tuple_projections.keys())
        .chain(guarded_tuple_projections.keys())
        .chain(direct_terminal_return_value_loads.keys())
        .chain(direct_local_loads.keys())
        .chain(direct_local_stores.keys())
        .chain(direct_global_loads.keys())
        .chain(direct_global_stores.keys())
        .chain(direct_field_loads.keys())
        .chain(direct_field_stores.keys())
        .chain(direct_index_loads.keys())
        .chain(direct_index_stores.keys())
        .chain(direct_list_contains.keys())
        .chain(direct_lengths.keys())
        .chain(direct_binaries.keys())
        .chain(direct_unaries.keys())
        .chain(direct_jumps.keys())
        .chain(direct_branches.keys())
        .chain(direct_returns.keys())
        .copied()
        .collect::<BTreeSet<_>>();
    if !directly_lower_procedure {
        lowered_states.clear();
    } else {
        // Eager compilation is limited to tiny procedures, while lazy
        // promotion pays code size only for procedures proven live. In both
        // cases give every verified position a CFG block so typed runtime
        // intrinsics remain inside the native poll instead of returning to
        // ECS merely because the position itself is semantic.
        lowered_states.extend(states.values().copied());
    }
    let positions_by_state = states
        .iter()
        .map(|(position, state)| (*state, *position))
        .collect::<BTreeMap<_, _>>();
    if lowered_states.is_empty() {
        // Declare every lazy body before the module's first finalization. On
        // x86-64 Cranelift's JIT PLT uses a signed 32-bit displacement; adding
        // a brand-new declaration after executable memory has been finalized
        // can place its GOT outside that range. Bodies remain first-use lazy.
        module.declare_function(
            &format!("dm_full_proc_{}", procedure.id),
            Linkage::Local,
            &full_resumable_signature(module),
        )?;
    }
    let function_id = if lowered_states.is_empty() {
        None
    } else {
        let mut context = module.make_context();
        context.func.signature = full_resumable_signature(module);
        let function_id = module.declare_function(
            &format!("dm_full_proc_{}", procedure.id),
            Linkage::Local,
            &context.func.signature,
        )?;
        let mut builder_context = FunctionBuilderContext::new();
        let mut function = FunctionBuilder::new(&mut context.func, &mut builder_context);
        let entry = function.create_block();
        function.append_block_params_for_function_params(entry);
        function.switch_to_block(entry);
        let mut tagged_equal_signature = Signature::new(function.func.signature.call_conv);
        tagged_equal_signature
            .params
            .push(AbiParam::new(types::F64));
        tagged_equal_signature.params.push(AbiParam::new(types::I8));
        tagged_equal_signature
            .params
            .push(AbiParam::new(types::F64));
        tagged_equal_signature.params.push(AbiParam::new(types::I8));
        tagged_equal_signature
            .returns
            .push(AbiParam::new(types::I8));
        let tagged_equal_signature = function.import_signature(tagged_equal_signature);
        let tagged_equal_callee = function.ins().iconst(
            module.target_config().pointer_type(),
            dm_tagged_equal as *const () as usize as i64,
        );
        let mut tagged_truthy_signature = Signature::new(function.func.signature.call_conv);
        tagged_truthy_signature
            .params
            .push(AbiParam::new(types::F64));
        tagged_truthy_signature
            .params
            .push(AbiParam::new(types::I8));
        tagged_truthy_signature
            .returns
            .push(AbiParam::new(types::I8));
        let tagged_truthy_signature = function.import_signature(tagged_truthy_signature);
        let tagged_truthy_callee = function.ins().iconst(
            module.target_config().pointer_type(),
            dm_tagged_truthy as *const () as usize as i64,
        );
        let mut runtime_helper_signature = Signature::new(function.func.signature.call_conv);
        runtime_helper_signature
            .params
            .push(AbiParam::new(module.target_config().pointer_type()));
        runtime_helper_signature
            .params
            .push(AbiParam::new(types::I32));
        runtime_helper_signature
            .params
            .push(AbiParam::new(types::I32));
        runtime_helper_signature
            .params
            .push(AbiParam::new(types::I32));
        runtime_helper_signature
            .params
            .push(AbiParam::new(module.target_config().pointer_type()));
        runtime_helper_signature
            .params
            .push(AbiParam::new(module.target_config().pointer_type()));
        runtime_helper_signature
            .params
            .push(AbiParam::new(module.target_config().pointer_type()));
        runtime_helper_signature
            .params
            .push(AbiParam::new(module.target_config().pointer_type()));
        runtime_helper_signature
            .params
            .push(AbiParam::new(module.target_config().pointer_type()));
        runtime_helper_signature
            .returns
            .push(AbiParam::new(types::I8));
        let runtime_helper_signature = function.import_signature(runtime_helper_signature);
        let state_pointer = function.block_params(entry)[1];
        let arguments_pointer = function.block_params(entry)[0];
        let slots_pointer = function.block_params(entry)[2];
        let tags_pointer = function.block_params(entry)[3];
        let fuel_pointer = function.block_params(entry)[4];
        let result_pointer = function.block_params(entry)[5];
        let dirty_pointer = function.block_params(entry)[6];
        let local_sources_pointer = function.block_params(entry)[7];
        let runtime_context_pointer = function.block_params(entry)[8];
        let runtime_helper_pointer = function.block_params(entry)[9];
        let runtime_sites_pointer = function.block_params(entry)[10];
        let state = function
            .ins()
            .load(types::I32, MemFlags::trusted(), state_pointer, 0);
        let invalid_block = function.create_block();
        let yielded_block = function.create_block();
        let dispatch_block = function.create_block();
        function.append_block_param(dispatch_block, types::I32);
        let mut state_blocks = BTreeMap::new();
        let mut dispatch = Switch::new();
        // Only directly lowered states get procedure-specific blocks. All other
        // states use one compact metadata-driven intrinsic call site below.
        for state_id in lowered_states.iter().copied() {
            let block = function.create_block();
            dispatch.set_entry(u128::from(state_id), block);
            state_blocks.insert(state_id, block);
        }
        function.ins().jump(dispatch_block, &[state]);
        function.seal_block(entry);
        function.switch_to_block(dispatch_block);
        let dispatched_state = function.block_params(dispatch_block)[0];
        let runtime_dispatch_entry = function.create_block();
        let runtime_dispatch_block = function.create_block();
        function.append_block_param(runtime_dispatch_block, types::I32);
        dispatch.emit(&mut function, dispatched_state, runtime_dispatch_entry);
        function.switch_to_block(runtime_dispatch_entry);
        function.seal_block(runtime_dispatch_entry);
        function
            .ins()
            .jump(runtime_dispatch_block, &[dispatched_state]);
        for (&state_id, &state_block) in &state_blocks {
            function.switch_to_block(state_block);
            if safepoint_states.contains(&state_id) {
                // Match the scheduler's exact fuel contract at every instruction
                // reached inside a batched trace. Terminators may still transfer
                // control after the final instruction consumed the budget.
                let remaining = function.ins().load(
                    module.target_config().pointer_type(),
                    MemFlags::trusted(),
                    fuel_pointer,
                    0,
                );
                let available = function.ins().icmp_imm(IntCC::NotEqual, remaining, 0);
                let execute_block = function.create_block();
                function
                    .ins()
                    .brif(available, execute_block, &[], yielded_block, &[]);
                function.switch_to_block(execute_block);
                let remaining = function.ins().iadd_imm(remaining, -1);
                function
                    .ins()
                    .store(MemFlags::trusted(), remaining, fuel_pointer, 0);
            }
            if direct_terminal_return_value_loads.contains_key(&state_id) {
                let payload = function.ins().load(
                    types::F64,
                    MemFlags::trusted(),
                    slots_pointer,
                    i32::try_from(return_value_slot.saturating_mul(8)).unwrap_or(i32::MAX),
                );
                function
                    .ins()
                    .store(MemFlags::trusted(), payload, result_pointer, 0);
                let complete_return_value = function.ins().iconst(types::I32, 10);
                function.ins().return_(&[complete_return_value]);
            } else if let Some((result, payload, tag, successor)) =
                direct_constants.get(&state_id).copied()
            {
                let payload = function.ins().f64const(payload);
                function.ins().store(
                    MemFlags::trusted(),
                    payload,
                    slots_pointer,
                    i32::try_from(result.saturating_mul(8)).unwrap_or(i32::MAX),
                );
                let tag = function.ins().iconst(types::I8, i64::from(tag));
                function.ins().store(
                    MemFlags::trusted(),
                    tag,
                    tags_pointer,
                    i32::try_from(result).unwrap_or(i32::MAX),
                );
                jump_to_full_successor(
                    &mut function,
                    &state_blocks,
                    dispatch_block,
                    state_pointer,
                    successor,
                );
            } else if let Some((result, argument, successor)) =
                direct_arguments.get(&state_id).copied()
            {
                let payload = function.ins().load(
                    types::F64,
                    MemFlags::trusted(),
                    arguments_pointer,
                    i32::try_from(argument.saturating_mul(8)).unwrap_or(i32::MAX),
                );
                let tag = function.ins().load(
                    types::I8,
                    MemFlags::trusted(),
                    tags_pointer,
                    i32::try_from(argument_tag_base + argument).unwrap_or(i32::MAX),
                );
                function.ins().store(
                    MemFlags::trusted(),
                    payload,
                    slots_pointer,
                    i32::try_from(result.saturating_mul(8)).unwrap_or(i32::MAX),
                );
                function.ins().store(
                    MemFlags::trusted(),
                    tag,
                    tags_pointer,
                    i32::try_from(result).unwrap_or(i32::MAX),
                );
                jump_to_full_successor(
                    &mut function,
                    &state_blocks,
                    dispatch_block,
                    state_pointer,
                    successor,
                );
            } else if let Some((result, successor)) =
                direct_return_tuple_loads.get(&state_id).copied()
            {
                let payload = function.ins().f64const(0.0);
                let tag = function
                    .ins()
                    .iconst(types::I8, i64::from(TAG_RETURN_VALUE_TUPLE));
                function.ins().store(
                    MemFlags::trusted(),
                    payload,
                    slots_pointer,
                    i32::try_from(result.saturating_mul(8)).unwrap_or(i32::MAX),
                );
                function.ins().store(
                    MemFlags::trusted(),
                    tag,
                    tags_pointer,
                    i32::try_from(result).unwrap_or(i32::MAX),
                );
                jump_to_full_successor(
                    &mut function,
                    &state_blocks,
                    dispatch_block,
                    state_pointer,
                    successor,
                );
            } else if let Some((outputs, successor)) = direct_bulk_references.get(&state_id) {
                // PushNRefs is a compact bytecode form for several independent
                // frame reads. Publish its TupleElement results straight into
                // their native SSA slots; the existing generation marker lets
                // each projection validate that this exact producer ran.
                let mut loaded = Vec::with_capacity(outputs.len());
                let mut transportable = None;
                for (result, source) in outputs {
                    let (payload, tag) = match *source {
                        DirectBulkReferenceSource::Null => (
                            function.ins().f64const(0.0),
                            function.ins().iconst(types::I8, i64::from(TAG_NULL)),
                        ),
                        DirectBulkReferenceSource::ReturnValue => (
                            function.ins().load(
                                types::F64,
                                MemFlags::trusted(),
                                slots_pointer,
                                i32::try_from(return_value_slot.saturating_mul(8))
                                    .unwrap_or(i32::MAX),
                            ),
                            function.ins().load(
                                types::I8,
                                MemFlags::trusted(),
                                tags_pointer,
                                i32::try_from(return_value_slot).unwrap_or(i32::MAX),
                            ),
                        ),
                        DirectBulkReferenceSource::Argument(argument) => (
                            function.ins().load(
                                types::F64,
                                MemFlags::trusted(),
                                arguments_pointer,
                                i32::try_from(argument.saturating_mul(8)).unwrap_or(i32::MAX),
                            ),
                            function.ins().load(
                                types::I8,
                                MemFlags::trusted(),
                                tags_pointer,
                                i32::try_from(argument_tag_base + argument).unwrap_or(i32::MAX),
                            ),
                        ),
                        DirectBulkReferenceSource::Local(local) => {
                            let slot = local_slot_base + local;
                            (
                                function.ins().load(
                                    types::F64,
                                    MemFlags::trusted(),
                                    slots_pointer,
                                    i32::try_from(slot.saturating_mul(8)).unwrap_or(i32::MAX),
                                ),
                                function.ins().load(
                                    types::I8,
                                    MemFlags::trusted(),
                                    tags_pointer,
                                    i32::try_from(slot).unwrap_or(i32::MAX),
                                ),
                            )
                        }
                        DirectBulkReferenceSource::Procedure(procedure) => (
                            function.ins().f64const(f64::from(procedure)),
                            function.ins().iconst(types::I8, i64::from(TAG_PROCEDURE)),
                        ),
                    };
                    let has_value = function.ins().icmp_imm(
                        IntCC::UnsignedGreaterThanOrEqual,
                        tag,
                        i64::from(TAG_NULL),
                    );
                    let supported_kind = function.ins().icmp_imm(
                        IntCC::UnsignedLessThanOrEqual,
                        tag,
                        i64::from(TAG_ASSOCIATIVE_LIST),
                    );
                    let supported = function.ins().band(has_value, supported_kind);
                    transportable = Some(match transportable {
                        Some(previous) => function.ins().band(previous, supported),
                        None => supported,
                    });
                    loaded.push((*result, payload, tag));
                }
                let publish_block = function.create_block();
                let slow_block = function.create_block();
                function.ins().brif(
                    transportable.expect("bulk reference has at least one output"),
                    publish_block,
                    &[],
                    slow_block,
                    &[],
                );
                function.switch_to_block(slow_block);
                function.seal_block(slow_block);
                let runtime_state = function.ins().iconst(types::I32, i64::from(state_id));
                function
                    .ins()
                    .jump(runtime_dispatch_block, &[runtime_state]);
                function.switch_to_block(publish_block);
                function.seal_block(publish_block);
                for (result, payload, tag) in loaded {
                    function.ins().store(
                        MemFlags::trusted(),
                        payload,
                        slots_pointer,
                        i32::try_from(result.saturating_mul(8)).unwrap_or(i32::MAX),
                    );
                    function.ins().store(
                        MemFlags::trusted(),
                        tag,
                        tags_pointer,
                        i32::try_from(result).unwrap_or(i32::MAX),
                    );
                    let generated = function.ins().iconst(types::I8, 2);
                    function.ins().store(
                        MemFlags::trusted(),
                        generated,
                        dirty_pointer,
                        i32::try_from(result).unwrap_or(i32::MAX),
                    );
                }
                jump_to_full_successor(
                    &mut function,
                    &state_blocks,
                    dispatch_block,
                    state_pointer,
                    *successor,
                );
            } else if let Some((result, tuple, successor)) =
                direct_return_tuple_projections.get(&state_id).copied()
            {
                let tuple_tag = function.ins().load(
                    types::I8,
                    MemFlags::trusted(),
                    tags_pointer,
                    i32::try_from(tuple).unwrap_or(i32::MAX),
                );
                let valid = function.ins().icmp_imm(
                    IntCC::Equal,
                    tuple_tag,
                    i64::from(TAG_RETURN_VALUE_TUPLE),
                );
                let project_block = function.create_block();
                let host_block = function.create_block();
                function
                    .ins()
                    .brif(valid, project_block, &[], host_block, &[]);
                function.switch_to_block(host_block);
                function.seal_block(host_block);
                let host_request = function.ins().iconst(types::I32, 4);
                function.ins().return_(&[host_request]);
                function.switch_to_block(project_block);
                function.seal_block(project_block);
                let payload = function.ins().load(
                    types::F64,
                    MemFlags::trusted(),
                    slots_pointer,
                    i32::try_from(return_value_slot.saturating_mul(8)).unwrap_or(i32::MAX),
                );
                let tag = function.ins().load(
                    types::I8,
                    MemFlags::trusted(),
                    tags_pointer,
                    i32::try_from(return_value_slot).unwrap_or(i32::MAX),
                );
                function.ins().store(
                    MemFlags::trusted(),
                    payload,
                    slots_pointer,
                    i32::try_from(result.saturating_mul(8)).unwrap_or(i32::MAX),
                );
                function.ins().store(
                    MemFlags::trusted(),
                    tag,
                    tags_pointer,
                    i32::try_from(result).unwrap_or(i32::MAX),
                );
                jump_to_full_successor(
                    &mut function,
                    &state_blocks,
                    dispatch_block,
                    state_pointer,
                    successor,
                );
            } else if let Some((result, successor)) =
                guarded_tuple_projections.get(&state_id).copied()
            {
                let projection_marker = function.ins().load(
                    types::I8,
                    MemFlags::trusted(),
                    dirty_pointer,
                    i32::try_from(result).unwrap_or(i32::MAX),
                );
                let scattered = function.ins().icmp_imm(IntCC::Equal, projection_marker, 2);
                let fast_block = function.create_block();
                let slow_block = function.create_block();
                function
                    .ins()
                    .brif(scattered, fast_block, &[], slow_block, &[]);
                function.switch_to_block(fast_block);
                function.seal_block(fast_block);
                let ordinary_dirty = function.ins().iconst(types::I8, 1);
                function.ins().store(
                    MemFlags::trusted(),
                    ordinary_dirty,
                    dirty_pointer,
                    i32::try_from(result).unwrap_or(i32::MAX),
                );
                jump_to_full_successor(
                    &mut function,
                    &state_blocks,
                    dispatch_block,
                    state_pointer,
                    successor,
                );
                function.switch_to_block(slow_block);
                function.seal_block(slow_block);
                let runtime_state = function.ins().iconst(types::I32, i64::from(state_id));
                function
                    .ins()
                    .jump(runtime_dispatch_block, &[runtime_state]);
            } else if let Some((result, value, successor)) = direct_lengths.get(&state_id).copied()
            {
                let helper = function.ins().load(
                    module.target_config().pointer_type(),
                    MemFlags::trusted(),
                    runtime_helper_pointer,
                    i32::try_from(
                        NATIVE_HELPER_DIRECT_LENGTH
                            .saturating_mul(std::mem::size_of::<NativeRuntimeHelper>()),
                    )
                    .unwrap_or(i32::MAX),
                );
                let value = function
                    .ins()
                    .iconst(types::I32, i64::try_from(value).unwrap_or(i64::MAX));
                let result_value = function
                    .ins()
                    .iconst(types::I32, i64::try_from(result).unwrap_or(i64::MAX));
                let zero = function.ins().iconst(types::I32, 0);
                let call = function.ins().call_indirect(
                    runtime_helper_signature,
                    helper,
                    &[
                        runtime_context_pointer,
                        value,
                        result_value,
                        zero,
                        slots_pointer,
                        tags_pointer,
                        fuel_pointer,
                        state_pointer,
                        dirty_pointer,
                    ],
                );
                let status = function.inst_results(call)[0];
                let completed = function.ins().icmp_imm(IntCC::Equal, status, 0);
                let completed_block = function.create_block();
                let failed_block = function.create_block();
                function
                    .ins()
                    .brif(completed, completed_block, &[], failed_block, &[]);
                function.switch_to_block(failed_block);
                function.seal_block(failed_block);
                let host_request = function.ins().iconst(types::I32, 4);
                function.ins().return_(&[host_request]);
                function.switch_to_block(completed_block);
                function.seal_block(completed_block);
                mark_full_slot_dirty(&mut function, dirty_pointer, result);
                jump_to_full_successor(
                    &mut function,
                    &state_blocks,
                    dispatch_block,
                    state_pointer,
                    successor,
                );
            } else if let Some((result, needle, collection, successor)) =
                direct_list_contains.get(&state_id).copied()
            {
                let helper = function.ins().load(
                    module.target_config().pointer_type(),
                    MemFlags::trusted(),
                    runtime_helper_pointer,
                    i32::try_from(
                        NATIVE_HELPER_DIRECT_LIST_CONTAINS
                            .saturating_mul(std::mem::size_of::<NativeRuntimeHelper>()),
                    )
                    .unwrap_or(i32::MAX),
                );
                let needle = function
                    .ins()
                    .iconst(types::I32, i64::try_from(needle).unwrap_or(i64::MAX));
                let collection = function
                    .ins()
                    .iconst(types::I32, i64::try_from(collection).unwrap_or(i64::MAX));
                let result_value = function
                    .ins()
                    .iconst(types::I32, i64::try_from(result).unwrap_or(i64::MAX));
                let call = function.ins().call_indirect(
                    runtime_helper_signature,
                    helper,
                    &[
                        runtime_context_pointer,
                        needle,
                        collection,
                        result_value,
                        slots_pointer,
                        tags_pointer,
                        fuel_pointer,
                        state_pointer,
                        dirty_pointer,
                    ],
                );
                let status = function.inst_results(call)[0];
                let completed = function.ins().icmp_imm(IntCC::Equal, status, 0);
                let completed_block = function.create_block();
                let failed_block = function.create_block();
                function
                    .ins()
                    .brif(completed, completed_block, &[], failed_block, &[]);
                function.switch_to_block(failed_block);
                function.seal_block(failed_block);
                let host_request = function.ins().iconst(types::I32, 4);
                function.ins().return_(&[host_request]);
                function.switch_to_block(completed_block);
                function.seal_block(completed_block);
                mark_full_slot_dirty(&mut function, dirty_pointer, result);
                if let Some(&projected) = direct_list_contains_projections.get(&state_id) {
                    let payload = function.ins().load(
                        types::F64,
                        MemFlags::trusted(),
                        slots_pointer,
                        i32::try_from(result.saturating_mul(8)).unwrap_or(i32::MAX),
                    );
                    let tag = function.ins().load(
                        types::I8,
                        MemFlags::trusted(),
                        tags_pointer,
                        i32::try_from(result).unwrap_or(i32::MAX),
                    );
                    function.ins().store(
                        MemFlags::trusted(),
                        payload,
                        slots_pointer,
                        i32::try_from(projected.saturating_mul(8)).unwrap_or(i32::MAX),
                    );
                    function.ins().store(
                        MemFlags::trusted(),
                        tag,
                        tags_pointer,
                        i32::try_from(projected).unwrap_or(i32::MAX),
                    );
                    let scattered = function.ins().iconst(types::I8, 2);
                    function.ins().store(
                        MemFlags::trusted(),
                        scattered,
                        dirty_pointer,
                        i32::try_from(projected).unwrap_or(i32::MAX),
                    );
                }
                jump_to_full_successor(
                    &mut function,
                    &state_blocks,
                    dispatch_block,
                    state_pointer,
                    successor,
                );
            } else if let Some((result, collection, key, successor)) =
                direct_index_loads.get(&state_id).copied()
            {
                let result_slot = result;
                let helper = function.ins().load(
                    module.target_config().pointer_type(),
                    MemFlags::trusted(),
                    runtime_helper_pointer,
                    i32::try_from(
                        NATIVE_HELPER_DIRECT_LOAD_INDEX
                            .saturating_mul(std::mem::size_of::<NativeRuntimeHelper>()),
                    )
                    .unwrap_or(i32::MAX),
                );
                let collection = function
                    .ins()
                    .iconst(types::I32, i64::try_from(collection).unwrap_or(i64::MAX));
                let key = function
                    .ins()
                    .iconst(types::I32, i64::try_from(key).unwrap_or(i64::MAX));
                let result = function
                    .ins()
                    .iconst(types::I32, i64::try_from(result).unwrap_or(i64::MAX));
                let call = function.ins().call_indirect(
                    runtime_helper_signature,
                    helper,
                    &[
                        runtime_context_pointer,
                        collection,
                        key,
                        result,
                        slots_pointer,
                        tags_pointer,
                        fuel_pointer,
                        state_pointer,
                        dirty_pointer,
                    ],
                );
                let status = function.inst_results(call)[0];
                let completed = function.ins().icmp_imm(IntCC::Equal, status, 0);
                let completed_block = function.create_block();
                let failed_block = function.create_block();
                function
                    .ins()
                    .brif(completed, completed_block, &[], failed_block, &[]);
                function.switch_to_block(failed_block);
                function.seal_block(failed_block);
                let host_request = function.ins().iconst(types::I32, 4);
                function.ins().return_(&[host_request]);
                function.switch_to_block(completed_block);
                function.seal_block(completed_block);
                mark_full_slot_dirty(&mut function, dirty_pointer, result_slot);
                jump_to_full_successor(
                    &mut function,
                    &state_blocks,
                    dispatch_block,
                    state_pointer,
                    successor,
                );
            } else if let Some((collection, key, value, successor)) =
                direct_index_stores.get(&state_id).copied()
            {
                let helper = function.ins().load(
                    module.target_config().pointer_type(),
                    MemFlags::trusted(),
                    runtime_helper_pointer,
                    i32::try_from(
                        NATIVE_HELPER_DIRECT_STORE_INDEX
                            .saturating_mul(std::mem::size_of::<NativeRuntimeHelper>()),
                    )
                    .unwrap_or(i32::MAX),
                );
                let collection = function
                    .ins()
                    .iconst(types::I32, i64::try_from(collection).unwrap_or(i64::MAX));
                let key = function
                    .ins()
                    .iconst(types::I32, i64::try_from(key).unwrap_or(i64::MAX));
                let value = function
                    .ins()
                    .iconst(types::I32, i64::try_from(value).unwrap_or(i64::MAX));
                let call = function.ins().call_indirect(
                    runtime_helper_signature,
                    helper,
                    &[
                        runtime_context_pointer,
                        collection,
                        key,
                        value,
                        slots_pointer,
                        tags_pointer,
                        fuel_pointer,
                        state_pointer,
                        dirty_pointer,
                    ],
                );
                let status = function.inst_results(call)[0];
                let completed = function.ins().icmp_imm(IntCC::Equal, status, 0);
                let completed_block = function.create_block();
                let failed_block = function.create_block();
                function
                    .ins()
                    .brif(completed, completed_block, &[], failed_block, &[]);
                function.switch_to_block(failed_block);
                function.seal_block(failed_block);
                let host_request = function.ins().iconst(types::I32, 4);
                function.ins().return_(&[host_request]);
                function.switch_to_block(completed_block);
                function.seal_block(completed_block);
                jump_to_full_successor(
                    &mut function,
                    &state_blocks,
                    dispatch_block,
                    state_pointer,
                    successor,
                );
            } else if let Some((result, object, name, successor)) =
                direct_field_loads.get(&state_id).copied()
            {
                let result_slot = result;
                let helper = function.ins().load(
                    module.target_config().pointer_type(),
                    MemFlags::trusted(),
                    runtime_helper_pointer,
                    i32::try_from(
                        NATIVE_HELPER_DIRECT_LOAD_FIELD
                            .saturating_mul(std::mem::size_of::<NativeRuntimeHelper>()),
                    )
                    .unwrap_or(i32::MAX),
                );
                let object = function
                    .ins()
                    .iconst(types::I32, i64::try_from(object).unwrap_or(i64::MAX));
                let result = function
                    .ins()
                    .iconst(types::I32, i64::try_from(result).unwrap_or(i64::MAX));
                let name = function.ins().iconst(types::I32, i64::from(name));
                let call = function.ins().call_indirect(
                    runtime_helper_signature,
                    helper,
                    &[
                        runtime_context_pointer,
                        object,
                        result,
                        name,
                        slots_pointer,
                        tags_pointer,
                        fuel_pointer,
                        state_pointer,
                        dirty_pointer,
                    ],
                );
                let status = function.inst_results(call)[0];
                let completed = function.ins().icmp_imm(IntCC::Equal, status, 0);
                let completed_block = function.create_block();
                let failed_block = function.create_block();
                function
                    .ins()
                    .brif(completed, completed_block, &[], failed_block, &[]);
                function.switch_to_block(failed_block);
                function.seal_block(failed_block);
                let host_request = function.ins().iconst(types::I32, 4);
                function.ins().return_(&[host_request]);
                function.switch_to_block(completed_block);
                function.seal_block(completed_block);
                mark_full_slot_dirty(&mut function, dirty_pointer, result_slot);
                jump_to_full_successor(
                    &mut function,
                    &state_blocks,
                    dispatch_block,
                    state_pointer,
                    successor,
                );
            } else if let Some((object, value, name, successor)) =
                direct_field_stores.get(&state_id).copied()
            {
                let helper = function.ins().load(
                    module.target_config().pointer_type(),
                    MemFlags::trusted(),
                    runtime_helper_pointer,
                    i32::try_from(
                        NATIVE_HELPER_DIRECT_STORE_FIELD
                            .saturating_mul(std::mem::size_of::<NativeRuntimeHelper>()),
                    )
                    .unwrap_or(i32::MAX),
                );
                let object = function
                    .ins()
                    .iconst(types::I32, i64::try_from(object).unwrap_or(i64::MAX));
                let value = function
                    .ins()
                    .iconst(types::I32, i64::try_from(value).unwrap_or(i64::MAX));
                let name = function.ins().iconst(types::I32, i64::from(name));
                let call = function.ins().call_indirect(
                    runtime_helper_signature,
                    helper,
                    &[
                        runtime_context_pointer,
                        object,
                        value,
                        name,
                        slots_pointer,
                        tags_pointer,
                        fuel_pointer,
                        state_pointer,
                        dirty_pointer,
                    ],
                );
                let status = function.inst_results(call)[0];
                let completed = function.ins().icmp_imm(IntCC::Equal, status, 0);
                let completed_block = function.create_block();
                let failed_block = function.create_block();
                function
                    .ins()
                    .brif(completed, completed_block, &[], failed_block, &[]);
                function.switch_to_block(failed_block);
                function.seal_block(failed_block);
                let host_request = function.ins().iconst(types::I32, 4);
                function.ins().return_(&[host_request]);
                function.switch_to_block(completed_block);
                function.seal_block(completed_block);
                jump_to_full_successor(
                    &mut function,
                    &state_blocks,
                    dispatch_block,
                    state_pointer,
                    successor,
                );
            } else if let Some((global, value, successor)) =
                direct_global_stores.get(&state_id).copied()
            {
                let helper = function.ins().load(
                    module.target_config().pointer_type(),
                    MemFlags::trusted(),
                    runtime_helper_pointer,
                    i32::try_from(
                        NATIVE_HELPER_DIRECT_STORE_GLOBAL
                            .saturating_mul(std::mem::size_of::<NativeRuntimeHelper>()),
                    )
                    .unwrap_or(i32::MAX),
                );
                let global = function.ins().iconst(types::I32, i64::from(global));
                let value_slot = function
                    .ins()
                    .iconst(types::I32, i64::try_from(value).unwrap_or(i64::MAX));
                let zero = function.ins().iconst(types::I32, 0);
                let call = function.ins().call_indirect(
                    runtime_helper_signature,
                    helper,
                    &[
                        runtime_context_pointer,
                        global,
                        value_slot,
                        zero,
                        slots_pointer,
                        tags_pointer,
                        fuel_pointer,
                        state_pointer,
                        dirty_pointer,
                    ],
                );
                let status = function.inst_results(call)[0];
                let completed = function.ins().icmp_imm(IntCC::Equal, status, 0);
                let completed_block = function.create_block();
                let failed_block = function.create_block();
                function
                    .ins()
                    .brif(completed, completed_block, &[], failed_block, &[]);
                function.switch_to_block(failed_block);
                function.seal_block(failed_block);
                let host_request = function.ins().iconst(types::I32, 4);
                function.ins().return_(&[host_request]);
                function.switch_to_block(completed_block);
                function.seal_block(completed_block);
                jump_to_full_successor(
                    &mut function,
                    &state_blocks,
                    dispatch_block,
                    state_pointer,
                    successor,
                );
            } else if let Some((result, global, successor)) =
                direct_global_loads.get(&state_id).copied()
            {
                let helper = function.ins().load(
                    module.target_config().pointer_type(),
                    MemFlags::trusted(),
                    runtime_helper_pointer,
                    i32::try_from(
                        NATIVE_HELPER_DIRECT_LOAD_GLOBAL
                            .saturating_mul(std::mem::size_of::<NativeRuntimeHelper>()),
                    )
                    .unwrap_or(i32::MAX),
                );
                let global = function.ins().iconst(types::I32, i64::from(global));
                let result_slot = function
                    .ins()
                    .iconst(types::I32, i64::try_from(result).unwrap_or(i64::MAX));
                let zero = function.ins().iconst(types::I32, 0);
                let call = function.ins().call_indirect(
                    runtime_helper_signature,
                    helper,
                    &[
                        runtime_context_pointer,
                        global,
                        result_slot,
                        zero,
                        slots_pointer,
                        tags_pointer,
                        fuel_pointer,
                        state_pointer,
                        dirty_pointer,
                    ],
                );
                let status = function.inst_results(call)[0];
                let completed = function.ins().icmp_imm(IntCC::Equal, status, 0);
                let completed_block = function.create_block();
                let failed_block = function.create_block();
                function
                    .ins()
                    .brif(completed, completed_block, &[], failed_block, &[]);
                function.switch_to_block(failed_block);
                function.seal_block(failed_block);
                let host_request = function.ins().iconst(types::I32, 4);
                function.ins().return_(&[host_request]);
                function.switch_to_block(completed_block);
                function.seal_block(completed_block);
                mark_full_slot_dirty(&mut function, dirty_pointer, result);
                jump_to_full_successor(
                    &mut function,
                    &state_blocks,
                    dispatch_block,
                    state_pointer,
                    successor,
                );
            } else if let Some((result, local, successor)) =
                direct_local_loads.get(&state_id).copied()
            {
                let local_slot = local_slot_base + local;
                let payload = function.ins().load(
                    types::F64,
                    MemFlags::trusted(),
                    slots_pointer,
                    i32::try_from(local_slot.saturating_mul(8)).unwrap_or(i32::MAX),
                );
                let tag = function.ins().load(
                    types::I8,
                    MemFlags::trusted(),
                    tags_pointer,
                    i32::try_from(local_slot).unwrap_or(i32::MAX),
                );
                // Concrete identity tags have stable ECS-owned provenance and can
                // remain entirely in the native frame. Undefined and truly opaque
                // host values still fail closed to canonical servicing.
                let has_value = function.ins().icmp_imm(
                    IntCC::UnsignedGreaterThanOrEqual,
                    tag,
                    i64::from(TAG_NULL),
                );
                let supported_kind = function.ins().icmp_imm(
                    IntCC::UnsignedLessThanOrEqual,
                    tag,
                    i64::from(TAG_ASSOCIATIVE_LIST),
                );
                let directly_transportable = function.ins().band(has_value, supported_kind);
                let load_block = function.create_block();
                let host_block = function.create_block();
                function
                    .ins()
                    .brif(directly_transportable, load_block, &[], host_block, &[]);
                function.switch_to_block(host_block);
                function.seal_block(host_block);
                let host_request = function.ins().iconst(types::I32, 4);
                function.ins().return_(&[host_request]);
                function.switch_to_block(load_block);
                function.seal_block(load_block);
                function.ins().store(
                    MemFlags::trusted(),
                    payload,
                    slots_pointer,
                    i32::try_from(result.saturating_mul(8)).unwrap_or(i32::MAX),
                );
                function.ins().store(
                    MemFlags::trusted(),
                    tag,
                    tags_pointer,
                    i32::try_from(result).unwrap_or(i32::MAX),
                );
                jump_to_full_successor(
                    &mut function,
                    &state_blocks,
                    dispatch_block,
                    state_pointer,
                    successor,
                );
            } else if let Some((result, lhs_slot, rhs_slot, operation, successor, guarded)) =
                direct_binaries.get(&state_id).copied()
            {
                let equality_result = if matches!(
                    operation,
                    BinaryOperation::Equal | BinaryOperation::NotEqual
                ) {
                    let lhs = function.ins().load(
                        types::F64,
                        MemFlags::trusted(),
                        slots_pointer,
                        i32::try_from(lhs_slot.saturating_mul(8)).unwrap_or(i32::MAX),
                    );
                    let lhs_tag = function.ins().load(
                        types::I8,
                        MemFlags::trusted(),
                        tags_pointer,
                        i32::try_from(lhs_slot).unwrap_or(i32::MAX),
                    );
                    let rhs = function.ins().load(
                        types::F64,
                        MemFlags::trusted(),
                        slots_pointer,
                        i32::try_from(rhs_slot.saturating_mul(8)).unwrap_or(i32::MAX),
                    );
                    let rhs_tag = function.ins().load(
                        types::I8,
                        MemFlags::trusted(),
                        tags_pointer,
                        i32::try_from(rhs_slot).unwrap_or(i32::MAX),
                    );
                    let call = function.ins().call_indirect(
                        tagged_equal_signature,
                        tagged_equal_callee,
                        &[lhs, lhs_tag, rhs, rhs_tag],
                    );
                    Some(function.inst_results(call)[0])
                } else {
                    None
                };
                if guarded {
                    let lhs_tag = function.ins().load(
                        types::I8,
                        MemFlags::trusted(),
                        tags_pointer,
                        i32::try_from(lhs_slot).unwrap_or(i32::MAX),
                    );
                    let rhs_tag = function.ins().load(
                        types::I8,
                        MemFlags::trusted(),
                        tags_pointer,
                        i32::try_from(rhs_slot).unwrap_or(i32::MAX),
                    );
                    let mut supported = if matches!(
                        operation,
                        BinaryOperation::Equal | BinaryOperation::NotEqual
                    ) {
                        function.ins().icmp_imm(
                            IntCC::UnsignedLessThanOrEqual,
                            equality_result.expect("equality helper result exists"),
                            1,
                        )
                    } else {
                        let lhs_number =
                            function
                                .ins()
                                .icmp_imm(IntCC::Equal, lhs_tag, i64::from(TAG_NUMBER));
                        let lhs_null =
                            function
                                .ins()
                                .icmp_imm(IntCC::Equal, lhs_tag, i64::from(TAG_NULL));
                        let rhs_number =
                            function
                                .ins()
                                .icmp_imm(IntCC::Equal, rhs_tag, i64::from(TAG_NUMBER));
                        let rhs_null =
                            function
                                .ins()
                                .icmp_imm(IntCC::Equal, rhs_tag, i64::from(TAG_NULL));
                        let lhs_numeric = function.ins().bor(lhs_number, lhs_null);
                        let rhs_numeric = function.ins().bor(rhs_number, rhs_null);
                        function.ins().band(lhs_numeric, rhs_numeric)
                    };
                    if matches!(operation, BinaryOperation::Divide) {
                        let rhs = function.ins().load(
                            types::F64,
                            MemFlags::trusted(),
                            slots_pointer,
                            i32::try_from(rhs_slot.saturating_mul(8)).unwrap_or(i32::MAX),
                        );
                        let zero = function.ins().f64const(0.0);
                        let nonzero = function.ins().fcmp(FloatCC::NotEqual, rhs, zero);
                        supported = function.ins().band(supported, nonzero);
                    }
                    let compute_block = function.create_block();
                    let host_block = function.create_block();
                    function
                        .ins()
                        .brif(supported, compute_block, &[], host_block, &[]);
                    function.switch_to_block(host_block);
                    function.seal_block(host_block);
                    let host_request = function.ins().iconst(types::I32, 4);
                    function.ins().return_(&[host_request]);
                    function.switch_to_block(compute_block);
                    function.seal_block(compute_block);
                }
                let lhs = function.ins().load(
                    types::F64,
                    MemFlags::trusted(),
                    slots_pointer,
                    i32::try_from(lhs_slot.saturating_mul(8)).unwrap_or(i32::MAX),
                );
                let rhs = function.ins().load(
                    types::F64,
                    MemFlags::trusted(),
                    slots_pointer,
                    i32::try_from(rhs_slot.saturating_mul(8)).unwrap_or(i32::MAX),
                );
                let value = match operation {
                    BinaryOperation::Add => function.ins().fadd(lhs, rhs),
                    BinaryOperation::Subtract => function.ins().fsub(lhs, rhs),
                    BinaryOperation::Multiply => function.ins().fmul(lhs, rhs),
                    BinaryOperation::Divide => function.ins().fdiv(lhs, rhs),
                    BinaryOperation::Equal | BinaryOperation::NotEqual => {
                        let mut equal = equality_result.expect("equality helper result exists");
                        if matches!(operation, BinaryOperation::NotEqual) {
                            equal = function.ins().bxor_imm(equal, 1);
                        }
                        let equal = function.ins().uextend(types::I64, equal);
                        function.ins().fcvt_from_uint(types::F64, equal)
                    }
                    BinaryOperation::Less
                    | BinaryOperation::LessEqual
                    | BinaryOperation::Greater
                    | BinaryOperation::GreaterEqual => {
                        let comparison = function.ins().fcmp(
                            match operation {
                                BinaryOperation::Less => FloatCC::LessThan,
                                BinaryOperation::LessEqual => FloatCC::LessThanOrEqual,
                                BinaryOperation::Greater => FloatCC::GreaterThan,
                                BinaryOperation::GreaterEqual => FloatCC::GreaterThanOrEqual,
                                _ => unreachable!(),
                            },
                            lhs,
                            rhs,
                        );
                        function.ins().fcvt_from_uint(types::F64, comparison)
                    }
                    _ => unreachable!(),
                };
                function.ins().store(
                    MemFlags::trusted(),
                    value,
                    slots_pointer,
                    i32::try_from(result.saturating_mul(8)).unwrap_or(i32::MAX),
                );
                let tag = function.ins().iconst(types::I8, i64::from(TAG_NUMBER));
                function.ins().store(
                    MemFlags::trusted(),
                    tag,
                    tags_pointer,
                    i32::try_from(result).unwrap_or(i32::MAX),
                );
                jump_to_full_successor(
                    &mut function,
                    &state_blocks,
                    dispatch_block,
                    state_pointer,
                    successor,
                );
            } else if let Some((result, source, operation, successor)) =
                direct_unaries.get(&state_id).copied()
            {
                let payload = function.ins().load(
                    types::F64,
                    MemFlags::trusted(),
                    slots_pointer,
                    i32::try_from(source.saturating_mul(8)).unwrap_or(i32::MAX),
                );
                let source_tag = function.ins().load(
                    types::I8,
                    MemFlags::trusted(),
                    tags_pointer,
                    i32::try_from(source).unwrap_or(i32::MAX),
                );
                let truthiness = matches!(operation, UnaryOperation::BooleanNot).then(|| {
                    let call = function.ins().call_indirect(
                        tagged_truthy_signature,
                        tagged_truthy_callee,
                        &[payload, source_tag],
                    );
                    function.inst_results(call)[0]
                });
                if matches!(
                    operation,
                    UnaryOperation::BooleanNot | UnaryOperation::IsNull
                ) {
                    let supported = if let Some(truthiness) = truthiness {
                        function
                            .ins()
                            .icmp_imm(IntCC::UnsignedLessThanOrEqual, truthiness, 1)
                    } else {
                        function.ins().icmp_imm(
                            IntCC::UnsignedGreaterThanOrEqual,
                            source_tag,
                            i64::from(TAG_NULL),
                        )
                    };
                    let compute_block = function.create_block();
                    let host_block = function.create_block();
                    function
                        .ins()
                        .brif(supported, compute_block, &[], host_block, &[]);
                    function.switch_to_block(host_block);
                    function.seal_block(host_block);
                    let host_request = function.ins().iconst(types::I32, 4);
                    function.ins().return_(&[host_request]);
                    function.switch_to_block(compute_block);
                    function.seal_block(compute_block);
                }
                let value = match operation {
                    UnaryOperation::IsNull => {
                        let is_null =
                            function
                                .ins()
                                .icmp_imm(IntCC::Equal, source_tag, i64::from(TAG_NULL));
                        function.ins().fcvt_from_uint(types::F64, is_null)
                    }
                    UnaryOperation::BooleanNot => {
                        let falsey = function
                            .ins()
                            .bxor_imm(truthiness.expect("truthiness helper result exists"), 1);
                        let falsey = function.ins().uextend(types::I64, falsey);
                        function.ins().fcvt_from_uint(types::F64, falsey)
                    }
                    operation => {
                        let is_number = function.ins().icmp_imm(
                            IntCC::Equal,
                            source_tag,
                            i64::from(TAG_NUMBER),
                        );
                        let zero = function.ins().f64const(0.0);
                        let numeric = function.ins().select(is_number, payload, zero);
                        let numeric = function.ins().fdemote(types::F32, numeric);
                        let result = match operation {
                            UnaryOperation::Negate => function.ins().fneg(numeric),
                            UnaryOperation::Abs => function.ins().fabs(numeric),
                            UnaryOperation::Sqrt => function.ins().sqrt(numeric),
                            UnaryOperation::BitNot => {
                                let integer = function.ins().fcvt_to_sint_sat(types::I32, numeric);
                                let inverted = function.ins().bnot(integer);
                                let masked = function.ins().band_imm(inverted, 0x00ff_ffff);
                                let value = function.ins().fcvt_from_sint(types::F32, masked);
                                value
                            }
                            _ => unreachable!(),
                        };
                        function.ins().fpromote(types::F64, result)
                    }
                };
                function.ins().store(
                    MemFlags::trusted(),
                    value,
                    slots_pointer,
                    i32::try_from(result.saturating_mul(8)).unwrap_or(i32::MAX),
                );
                let tag = function.ins().iconst(types::I8, i64::from(TAG_NUMBER));
                function.ins().store(
                    MemFlags::trusted(),
                    tag,
                    tags_pointer,
                    i32::try_from(result).unwrap_or(i32::MAX),
                );
                jump_to_full_successor(
                    &mut function,
                    &state_blocks,
                    dispatch_block,
                    state_pointer,
                    successor,
                );
            } else if let Some((local, source, successor)) =
                direct_local_stores.get(&state_id).copied()
            {
                let local_slot = local_slot_base + local;
                let payload = function.ins().load(
                    types::F64,
                    MemFlags::trusted(),
                    slots_pointer,
                    i32::try_from(source.saturating_mul(8)).unwrap_or(i32::MAX),
                );
                let tag = function.ins().load(
                    types::I8,
                    MemFlags::trusted(),
                    tags_pointer,
                    i32::try_from(source).unwrap_or(i32::MAX),
                );
                // Every concrete native tag is losslessly transportable. ECS owns
                // the identity table behind list tags, so list locals can remain
                // in the persistent native frame just like entities and scalars.
                // Only undefined/opaque host-only values need canonical servicing.
                let has_value = function.ins().icmp_imm(
                    IntCC::UnsignedGreaterThanOrEqual,
                    tag,
                    i64::from(TAG_NULL),
                );
                let supported_kind = function.ins().icmp_imm(
                    IntCC::UnsignedLessThanOrEqual,
                    tag,
                    i64::from(TAG_ASSOCIATIVE_LIST),
                );
                let directly_transportable = function.ins().band(has_value, supported_kind);
                let store_block = function.create_block();
                let host_block = function.create_block();
                function
                    .ins()
                    .brif(directly_transportable, store_block, &[], host_block, &[]);
                function.switch_to_block(host_block);
                function.seal_block(host_block);
                let host_request = function.ins().iconst(types::I32, 4);
                function.ins().return_(&[host_request]);
                function.switch_to_block(store_block);
                function.seal_block(store_block);
                function.ins().store(
                    MemFlags::trusted(),
                    payload,
                    slots_pointer,
                    i32::try_from(local_slot.saturating_mul(8)).unwrap_or(i32::MAX),
                );
                function.ins().store(
                    MemFlags::trusted(),
                    tag,
                    tags_pointer,
                    i32::try_from(local_slot).unwrap_or(i32::MAX),
                );
                mark_full_slot_dirty(&mut function, dirty_pointer, local_slot);
                let source = function.ins().iconst(
                    module.target_config().pointer_type(),
                    i64::try_from(source).unwrap_or(i64::MAX),
                );
                function.ins().store(
                    MemFlags::trusted(),
                    source,
                    local_sources_pointer,
                    i32::try_from(local.saturating_mul(std::mem::size_of::<usize>()))
                        .unwrap_or(i32::MAX),
                );
                jump_to_full_successor(
                    &mut function,
                    &state_blocks,
                    dispatch_block,
                    state_pointer,
                    successor,
                );
            } else if let Some((successor, transfers)) = direct_jumps.get(&state_id) {
                // Edge arguments are parallel assignments. Load every source
                // before writing any target so swaps and back-edges retain exact
                // SSA semantics while remaining inside the native trace.
                let transfers = transfers
                    .iter()
                    .map(|(target, source)| {
                        let payload = function.ins().load(
                            types::F64,
                            MemFlags::trusted(),
                            slots_pointer,
                            i32::try_from(source.saturating_mul(8)).unwrap_or(i32::MAX),
                        );
                        let tag = function.ins().load(
                            types::I8,
                            MemFlags::trusted(),
                            tags_pointer,
                            i32::try_from(*source).unwrap_or(i32::MAX),
                        );
                        (*target, payload, tag)
                    })
                    .collect::<Vec<_>>();
                if !transfers.is_empty() {
                    let mut transportable = None;
                    for (_, _, tag) in &transfers {
                        let has_value = function.ins().icmp_imm(
                            IntCC::UnsignedGreaterThanOrEqual,
                            *tag,
                            i64::from(TAG_NULL),
                        );
                        let supported_kind = function.ins().icmp_imm(
                            IntCC::UnsignedLessThanOrEqual,
                            *tag,
                            i64::from(TAG_ASSOCIATIVE_LIST),
                        );
                        let supported = function.ins().band(has_value, supported_kind);
                        transportable = Some(match transportable {
                            Some(previous) => function.ins().band(previous, supported),
                            None => supported,
                        });
                    }
                    let transfer_block = function.create_block();
                    let host_block = function.create_block();
                    function.ins().brif(
                        transportable.expect("non-empty edge has a transport guard"),
                        transfer_block,
                        &[],
                        host_block,
                        &[],
                    );
                    function.switch_to_block(host_block);
                    function.seal_block(host_block);
                    let host_request = function.ins().iconst(types::I32, 4);
                    function.ins().return_(&[host_request]);
                    function.switch_to_block(transfer_block);
                    function.seal_block(transfer_block);
                }
                for (target, payload, tag) in transfers {
                    function.ins().store(
                        MemFlags::trusted(),
                        payload,
                        slots_pointer,
                        i32::try_from(target.saturating_mul(8)).unwrap_or(i32::MAX),
                    );
                    function.ins().store(
                        MemFlags::trusted(),
                        tag,
                        tags_pointer,
                        i32::try_from(target).unwrap_or(i32::MAX),
                    );
                }
                jump_to_full_successor(
                    &mut function,
                    &state_blocks,
                    dispatch_block,
                    state_pointer,
                    *successor,
                );
            } else if let Some((
                condition_slot,
                is_null_test,
                when_true,
                true_transfers,
                when_false,
                false_transfers,
            )) = direct_branches.get(&state_id)
            {
                let tag = function.ins().load(
                    types::I8,
                    MemFlags::trusted(),
                    tags_pointer,
                    i32::try_from(*condition_slot).unwrap_or(i32::MAX),
                );
                let branch_block = function.create_block();
                let host_block = function.create_block();
                let condition = if *is_null_test {
                    function
                        .ins()
                        .icmp_imm(IntCC::Equal, tag, i64::from(TAG_NULL))
                } else {
                    let payload = function.ins().load(
                        types::F64,
                        MemFlags::trusted(),
                        slots_pointer,
                        i32::try_from(condition_slot.saturating_mul(8)).unwrap_or(i32::MAX),
                    );
                    let call = function.ins().call_indirect(
                        tagged_truthy_signature,
                        tagged_truthy_callee,
                        &[payload, tag],
                    );
                    let truthiness = function.inst_results(call)[0];
                    let can_branch =
                        function
                            .ins()
                            .icmp_imm(IntCC::UnsignedLessThanOrEqual, truthiness, 1);
                    function
                        .ins()
                        .brif(can_branch, branch_block, &[], host_block, &[]);
                    function.switch_to_block(host_block);
                    function.seal_block(host_block);
                    let host_request = function.ins().iconst(types::I32, 4);
                    function.ins().return_(&[host_request]);
                    function.switch_to_block(branch_block);
                    function.seal_block(branch_block);
                    function.ins().icmp_imm(IntCC::Equal, truthiness, 1)
                };
                let true_edge = function.create_block();
                let false_edge = function.create_block();
                function
                    .ins()
                    .brif(condition, true_edge, &[], false_edge, &[]);

                for (edge, successor, transfers) in [
                    (true_edge, *when_true, true_transfers),
                    (false_edge, *when_false, false_transfers),
                ] {
                    function.switch_to_block(edge);
                    function.seal_block(edge);
                    let transfers = transfers
                        .iter()
                        .map(|(target, source)| {
                            let payload = function.ins().load(
                                types::F64,
                                MemFlags::trusted(),
                                slots_pointer,
                                i32::try_from(source.saturating_mul(8)).unwrap_or(i32::MAX),
                            );
                            let tag = function.ins().load(
                                types::I8,
                                MemFlags::trusted(),
                                tags_pointer,
                                i32::try_from(*source).unwrap_or(i32::MAX),
                            );
                            (*target, payload, tag)
                        })
                        .collect::<Vec<_>>();
                    if !transfers.is_empty() {
                        let mut transportable = None;
                        for (_, _, tag) in &transfers {
                            let has_value = function.ins().icmp_imm(
                                IntCC::UnsignedGreaterThanOrEqual,
                                *tag,
                                i64::from(TAG_NULL),
                            );
                            let supported_kind = function.ins().icmp_imm(
                                IntCC::UnsignedLessThanOrEqual,
                                *tag,
                                i64::from(TAG_ASSOCIATIVE_LIST),
                            );
                            let supported = function.ins().band(has_value, supported_kind);
                            transportable = Some(match transportable {
                                Some(previous) => function.ins().band(previous, supported),
                                None => supported,
                            });
                        }
                        let transfer_block = function.create_block();
                        let host_block = function.create_block();
                        function.ins().brif(
                            transportable.expect("non-empty edge has a transport guard"),
                            transfer_block,
                            &[],
                            host_block,
                            &[],
                        );
                        function.switch_to_block(host_block);
                        function.seal_block(host_block);
                        let host_request = function.ins().iconst(types::I32, 4);
                        function.ins().return_(&[host_request]);
                        function.switch_to_block(transfer_block);
                        function.seal_block(transfer_block);
                    }
                    for (target, payload, tag) in transfers {
                        function.ins().store(
                            MemFlags::trusted(),
                            payload,
                            slots_pointer,
                            i32::try_from(target.saturating_mul(8)).unwrap_or(i32::MAX),
                        );
                        function.ins().store(
                            MemFlags::trusted(),
                            tag,
                            tags_pointer,
                            i32::try_from(target).unwrap_or(i32::MAX),
                        );
                    }
                    jump_to_full_successor(
                        &mut function,
                        &state_blocks,
                        dispatch_block,
                        state_pointer,
                        successor,
                    );
                }
            } else if let Some((fallthrough, fallthrough_transfers, target, target_transfers)) =
                runtime_branches.get(&state_id)
            {
                let helper_available =
                    function
                        .ins()
                        .icmp_imm(IntCC::NotEqual, runtime_helper_pointer, 0);
                let helper_block = function.create_block();
                let host_block = function.create_block();
                function
                    .ins()
                    .brif(helper_available, helper_block, &[], host_block, &[]);
                function.switch_to_block(helper_block);
                function.seal_block(helper_block);
                let helper_callee = function.ins().load(
                    module.target_config().pointer_type(),
                    MemFlags::trusted(),
                    runtime_helper_pointer,
                    i32::try_from(
                        NATIVE_HELPER_TERMINATOR
                            * usize::from(module.target_config().pointer_bytes()),
                    )
                    .unwrap_or(i32::MAX),
                );
                let block = match positions_by_state[&state_id] {
                    FullStatePosition::Terminator { block } => block,
                    _ => unreachable!("runtime branch state is a terminator"),
                };
                let block_value = function.ins().iconst(types::I32, i64::from(block));
                let block_index = procedure
                    .blocks
                    .iter()
                    .position(|candidate| candidate.id.0 == block)
                    .expect("verified runtime branch block exists");
                let block_index_value = function
                    .ins()
                    .iconst(types::I32, i64::try_from(block_index).unwrap_or(i64::MAX));
                let terminator_marker = function.ins().iconst(types::I32, -1);
                let call = function.ins().call_indirect(
                    runtime_helper_signature,
                    helper_callee,
                    &[
                        runtime_context_pointer,
                        block_value,
                        block_index_value,
                        terminator_marker,
                        slots_pointer,
                        tags_pointer,
                        fuel_pointer,
                        state_pointer,
                        dirty_pointer,
                    ],
                );
                let selected = function.inst_results(call)[0];
                let is_fallthrough = function.ins().icmp_imm(IntCC::Equal, selected, 10);
                let fallthrough_edge = function.create_block();
                let target_or_host = function.create_block();
                function
                    .ins()
                    .brif(is_fallthrough, fallthrough_edge, &[], target_or_host, &[]);
                function.switch_to_block(target_or_host);
                function.seal_block(target_or_host);
                let is_target = function.ins().icmp_imm(IntCC::Equal, selected, 11);
                let target_edge = function.create_block();
                function
                    .ins()
                    .brif(is_target, target_edge, &[], host_block, &[]);

                for (edge, successor, transfers) in [
                    (fallthrough_edge, *fallthrough, fallthrough_transfers),
                    (target_edge, *target, target_transfers),
                ] {
                    function.switch_to_block(edge);
                    function.seal_block(edge);
                    let transfers = transfers
                        .iter()
                        .map(|(target, source)| {
                            let payload = function.ins().load(
                                types::F64,
                                MemFlags::trusted(),
                                slots_pointer,
                                i32::try_from(source.saturating_mul(8)).unwrap_or(i32::MAX),
                            );
                            let tag = function.ins().load(
                                types::I8,
                                MemFlags::trusted(),
                                tags_pointer,
                                i32::try_from(*source).unwrap_or(i32::MAX),
                            );
                            (*target, payload, tag)
                        })
                        .collect::<Vec<_>>();
                    if !transfers.is_empty() {
                        let mut transportable = None;
                        for (_, _, tag) in &transfers {
                            let has_value = function.ins().icmp_imm(
                                IntCC::UnsignedGreaterThanOrEqual,
                                *tag,
                                i64::from(TAG_NULL),
                            );
                            let supported_kind = function.ins().icmp_imm(
                                IntCC::UnsignedLessThanOrEqual,
                                *tag,
                                i64::from(TAG_ASSOCIATIVE_LIST),
                            );
                            let supported = function.ins().band(has_value, supported_kind);
                            transportable = Some(match transportable {
                                Some(previous) => function.ins().band(previous, supported),
                                None => supported,
                            });
                        }
                        let transfer_block = function.create_block();
                        function.ins().brif(
                            transportable.expect("non-empty runtime edge has a transport guard"),
                            transfer_block,
                            &[],
                            host_block,
                            &[],
                        );
                        function.switch_to_block(transfer_block);
                        function.seal_block(transfer_block);
                    }
                    for (target, payload, tag) in transfers {
                        function.ins().store(
                            MemFlags::trusted(),
                            payload,
                            slots_pointer,
                            i32::try_from(target.saturating_mul(8)).unwrap_or(i32::MAX),
                        );
                        function.ins().store(
                            MemFlags::trusted(),
                            tag,
                            tags_pointer,
                            i32::try_from(target).unwrap_or(i32::MAX),
                        );
                    }
                    jump_to_full_successor(
                        &mut function,
                        &state_blocks,
                        dispatch_block,
                        state_pointer,
                        successor,
                    );
                }
                function.switch_to_block(host_block);
                function.seal_block(host_block);
                let host_request = function.ins().iconst(types::I32, 4);
                function.ins().return_(&[host_request]);
            } else if direct_returns.contains_key(&state_id) {
                let complete = function.ins().iconst(types::I32, 8);
                function.ins().return_(&[complete]);
            } else {
                let runtime_state = function.ins().iconst(types::I32, i64::from(state_id));
                function
                    .ins()
                    .jump(runtime_dispatch_block, &[runtime_state]);
            }
        }

        // A semantic state performs one indirect call chosen from compile-time
        // metadata. This retains typed intrinsic selection without emitting a
        // duplicate Cranelift block for every MIR instruction in the world.
        function.switch_to_block(runtime_dispatch_block);
        let runtime_state = function.block_params(runtime_dispatch_block)[0];
        let table_available = function
            .ins()
            .icmp_imm(IntCC::NotEqual, runtime_helper_pointer, 0);
        let sites_available = function
            .ins()
            .icmp_imm(IntCC::NotEqual, runtime_sites_pointer, 0);
        let metadata_available = function.ins().band(table_available, sites_available);
        let invoke_helper_block = function.create_block();
        let host_block = function.create_block();
        function.ins().brif(
            metadata_available,
            invoke_helper_block,
            &[],
            host_block,
            &[],
        );
        function.switch_to_block(invoke_helper_block);
        function.seal_block(invoke_helper_block);
        let pointer_type = module.target_config().pointer_type();
        let state_index = function.ins().uextend(pointer_type, runtime_state);
        let site_offset = function.ins().imul_imm(state_index, 16);
        let site_pointer = function.ins().iadd(runtime_sites_pointer, site_offset);
        let helper_slot = function
            .ins()
            .load(types::I32, MemFlags::trusted(), site_pointer, 0);
        let block_value = function
            .ins()
            .load(types::I32, MemFlags::trusted(), site_pointer, 4);
        let block_index_value =
            function
                .ins()
                .load(types::I32, MemFlags::trusted(), site_pointer, 8);
        let instruction_value =
            function
                .ins()
                .load(types::I32, MemFlags::trusted(), site_pointer, 12);
        let helper_index = function.ins().uextend(pointer_type, helper_slot);
        let helper_offset = function.ins().imul_imm(
            helper_index,
            i64::from(module.target_config().pointer_bytes()),
        );
        let helper_pointer = function.ins().iadd(runtime_helper_pointer, helper_offset);
        let helper_callee =
            function
                .ins()
                .load(pointer_type, MemFlags::trusted(), helper_pointer, 0);
        let call = function.ins().call_indirect(
            runtime_helper_signature,
            helper_callee,
            &[
                runtime_context_pointer,
                block_value,
                block_index_value,
                instruction_value,
                slots_pointer,
                tags_pointer,
                fuel_pointer,
                state_pointer,
                dirty_pointer,
            ],
        );
        let helper_result = function.inst_results(call)[0];
        let completed = function.ins().icmp_imm(IntCC::Equal, helper_result, 0);
        let resume_block = function.create_block();
        let yield_or_host_block = function.create_block();
        function
            .ins()
            .brif(completed, resume_block, &[], yield_or_host_block, &[]);
        function.switch_to_block(yield_or_host_block);
        function.seal_block(yield_or_host_block);
        let should_yield = function.ins().icmp_imm(IntCC::Equal, helper_result, 2);
        function
            .ins()
            .brif(should_yield, yielded_block, &[], host_block, &[]);
        function.switch_to_block(resume_block);
        function.seal_block(resume_block);
        let resumed_state = function
            .ins()
            .load(types::I32, MemFlags::trusted(), state_pointer, 0);
        function.ins().jump(dispatch_block, &[resumed_state]);
        function.switch_to_block(host_block);
        function.seal_block(host_block);
        let host_request = function.ins().iconst(types::I32, 4);
        function.ins().return_(&[host_request]);
        function.switch_to_block(yielded_block);
        let yielded = function.ins().iconst(types::I32, 1);
        function.ins().return_(&[yielded]);
        function.switch_to_block(invalid_block);
        let invalid = function.ins().iconst(types::I32, 5);
        function.ins().return_(&[invalid]);
        function.seal_all_blocks();
        function.finalize();
        module.define_function(function_id, &mut context)?;
        module.clear_context(&mut context);
        Some(function_id)
    };

    let positions = states
        .iter()
        .map(|(position, state)| (*state, *position))
        .collect::<BTreeMap<_, _>>();
    let mut instruction_results = BTreeMap::new();
    let mut sequential_successors = BTreeMap::new();
    for block in &procedure.blocks {
        for (instruction_index, instruction) in block.instructions.iter().enumerate() {
            let state = states[&FullStatePosition::Instruction {
                block: block.id.0,
                instruction: instruction_index,
            }];
            instruction_results.insert(state, instruction.result.map(|value| value.0 as usize));
            let successor = if instruction_index + 1 < block.instructions.len() {
                states[&FullStatePosition::Instruction {
                    block: block.id.0,
                    instruction: instruction_index + 1,
                }]
            } else {
                states[&FullStatePosition::Terminator { block: block.id.0 }]
            };
            sequential_successors.insert(state, successor);
        }
    }
    let direct_results = direct_constants
        .iter()
        .map(|(state, (result, _, _, _))| (*state, *result))
        .chain(
            direct_arguments
                .iter()
                .map(|(state, (result, _, _))| (*state, *result)),
        )
        .chain(
            direct_return_tuple_projections
                .iter()
                .map(|(state, (result, _, _))| (*state, *result)),
        )
        .chain(
            direct_local_loads
                .iter()
                .map(|(state, (result, _, _))| (*state, *result)),
        )
        .chain(
            direct_global_loads
                .iter()
                .map(|(state, (result, _, _))| (*state, *result)),
        )
        .chain(
            direct_field_loads
                .iter()
                .map(|(state, (result, _, _, _))| (*state, *result)),
        )
        .chain(
            direct_index_loads
                .iter()
                .map(|(state, (result, _, _, _))| (*state, *result)),
        )
        .chain(
            direct_list_contains
                .iter()
                .map(|(state, (result, _, _, _))| (*state, *result)),
        )
        .chain(
            direct_lengths
                .iter()
                .map(|(state, (result, _, _))| (*state, *result)),
        )
        .chain(
            direct_binaries
                .iter()
                .map(|(state, (result, _, _, _, _, _))| (*state, *result)),
        )
        .chain(
            direct_unaries
                .iter()
                .map(|(state, (result, _, _, _))| (*state, *result)),
        )
        .collect::<BTreeMap<_, _>>();
    let direct_state_count = function_id.map_or(0, |_| {
        direct_results.len()
            + direct_return_tuple_loads.len()
            + direct_bulk_references.len()
            + guarded_tuple_projections.len()
            + direct_terminal_return_value_loads.len()
            + direct_local_stores.len()
            + direct_global_stores.len()
            + direct_field_stores.len()
            + direct_index_stores.len()
            + direct_jumps.len()
            + direct_branches.len()
            + runtime_branches.len()
            + direct_returns.len()
    });
    let runtime_edge_transfers = procedure
        .blocks
        .iter()
        .filter_map(|block| match &block.terminator {
            Terminator::OpenDreamBranch {
                fallthrough,
                fallthrough_arguments,
                target,
                target_arguments,
                ..
            } => Some((
                block,
                fallthrough,
                fallthrough_arguments,
                target,
                target_arguments,
            )),
            _ => None,
        })
        .flat_map(
            |(block, fallthrough, fallthrough_arguments, target, target_arguments)| {
                [
                    (*fallthrough, fallthrough_arguments.as_slice()),
                    (*target, target_arguments.as_slice()),
                ]
                .into_iter()
                .map(move |(target, arguments)| {
                    let source = states[&FullStatePosition::Terminator { block: block.id.0 }];
                    let target_block = procedure
                        .blocks
                        .iter()
                        .find(|candidate| candidate.id == target)
                        .expect("verified OpenDream edge target exists");
                    let successor = if target_block.instructions.is_empty() {
                        states[&FullStatePosition::Terminator { block: target.0 }]
                    } else {
                        states[&FullStatePosition::Instruction {
                            block: target.0,
                            instruction: 0,
                        }]
                    };
                    let transfers = target_block
                        .parameters
                        .iter()
                        .zip(arguments)
                        .map(|(parameter, argument)| {
                            (parameter.value.0 as usize, argument.0 as usize)
                        })
                        .collect::<Vec<_>>();
                    ((source, successor), transfers)
                })
            },
        );
    let edge_transfers: BTreeMap<(u32, u32), Vec<(usize, usize)>> = direct_jumps
        .iter()
        .map(|(state, (successor, transfers))| ((*state, *successor), transfers.clone()))
        .chain(direct_branches.iter().flat_map(
            |(state, (_, _, when_true, true_transfers, when_false, false_transfers))| {
                [
                    ((*state, *when_true), true_transfers.clone()),
                    ((*state, *when_false), false_transfers.clone()),
                ]
            },
        ))
        .chain(runtime_branches.iter().flat_map(
            |(state, (fallthrough, fallthrough_transfers, target, target_transfers))| {
                [
                    ((*state, *fallthrough), fallthrough_transfers.clone()),
                    ((*state, *target), target_transfers.clone()),
                ]
            },
        ))
        .chain(runtime_edge_transfers)
        .collect();
    let resolved_enumerators = procedure
        .blocks
        .iter()
        .filter_map(|block| {
            let Terminator::OpenDreamBranch {
                opcode,
                operands,
                fallthrough,
                target,
                ..
            } = &block.terminator
            else {
                return None;
            };
            if !matches!(*opcode, 0x3b | 0x43) {
                return None;
            }
            let enumerator = operands.iter().find_map(|operand| match operand {
                OpenDreamOperand::Enumerator(id) => Some(*id),
                _ => None,
            })?;
            let destinations = operands
                .iter()
                .filter_map(|operand| match operand {
                    OpenDreamOperand::Reference { kind, payload }
                        if matches!((*kind, *payload), (9 | 10, Some(_))) =>
                    {
                        Some((*kind, *payload))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
            if destinations.len() != if *opcode == 0x43 { 2 } else { 1 } {
                return None;
            }
            Some((
                states[&FullStatePosition::Terminator { block: block.id.0 }],
                ResolvedEnumeratorSite {
                    enumerator,
                    destinations,
                    fallthrough: fallthrough.0,
                    target: target.0,
                },
            ))
        })
        .collect::<BTreeMap<_, _>>();
    let resolved_dereferences = procedure
        .blocks
        .iter()
        .flat_map(|block| {
            block
                .instructions
                .iter()
                .enumerate()
                .filter_map(move |(instruction, value)| {
                    let Operation::OpenDream {
                        opcode: 0x86,
                        operands,
                        inputs,
                        output_count: 1,
                    } = &value.operation
                    else {
                        return None;
                    };
                    let (kind, payload) = operands.iter().find_map(|operand| match operand {
                        OpenDreamOperand::Reference { kind, payload } => Some((*kind, *payload)),
                        _ => None,
                    })?;
                    let name = operands.iter().find_map(|operand| match operand {
                        OpenDreamOperand::String(name) => Some(*name),
                        _ => None,
                    })?;
                    Some((
                        states[&FullStatePosition::Instruction {
                            block: block.id.0,
                            instruction,
                        }],
                        ResolvedDereferenceSite {
                            kind,
                            payload,
                            name,
                            inputs: inputs.iter().map(|value| value.0 as usize).collect(),
                            result: value.result?.0 as usize,
                            block: block.id.0,
                        },
                    ))
                })
        })
        .collect::<BTreeMap<_, _>>();
    let resolved_create_lists = procedure
        .blocks
        .iter()
        .flat_map(|block| {
            block
                .instructions
                .iter()
                .enumerate()
                .filter_map(move |(instruction, value)| {
                    let Operation::CreateList { values } = &value.operation else {
                        return None;
                    };
                    Some((
                        states[&FullStatePosition::Instruction {
                            block: block.id.0,
                            instruction,
                        }],
                        ResolvedCreateListSite {
                            inputs: values.iter().map(|value| value.0 as usize).collect(),
                            result: value.result?.0 as usize,
                        },
                    ))
                })
        })
        .collect::<BTreeMap<_, _>>();
    let resolved_create_objects = procedure
        .blocks
        .iter()
        .flat_map(|block| {
            block
                .instructions
                .iter()
                .enumerate()
                .filter_map(move |(instruction, value)| {
                    let Operation::OpenDream {
                        opcode: 0x2e,
                        operands,
                        inputs,
                        output_count,
                    } = &value.operation
                    else {
                        return None;
                    };
                    let argument_type = operands
                        .iter()
                        .find_map(|operand| match operand {
                            OpenDreamOperand::ArgumentType(value) => Some(*value),
                            _ => None,
                        })
                        .unwrap_or(0);
                    Some((
                        states[&FullStatePosition::Instruction {
                            block: block.id.0,
                            instruction,
                        }],
                        ResolvedCreateObjectSite {
                            inputs: inputs.iter().map(|value| value.0 as usize).collect(),
                            result: value.result?.0 as usize,
                            argument_type,
                            output_count: *output_count,
                        },
                    ))
                })
        })
        .collect::<BTreeMap<_, _>>();
    let resolved_initial_fields = procedure
        .blocks
        .iter()
        .flat_map(|block| {
            block
                .instructions
                .iter()
                .enumerate()
                .filter_map(move |(instruction, value)| {
                    let Operation::OpenDream {
                        opcode: 0x47,
                        inputs,
                        output_count: 1,
                        ..
                    } = &value.operation
                    else {
                        return None;
                    };
                    Some((
                        states[&FullStatePosition::Instruction {
                            block: block.id.0,
                            instruction,
                        }],
                        ResolvedInitialFieldSite {
                            owner: inputs.first().map(|value| value.0 as usize),
                            name: inputs.get(1).map(|value| value.0 as usize),
                            result: value.result?.0 as usize,
                        },
                    ))
                })
        })
        .collect::<BTreeMap<_, _>>();
    let resolved_associative_lists = procedure
        .blocks
        .iter()
        .flat_map(|block| {
            block
                .instructions
                .iter()
                .enumerate()
                .filter_map(move |(instruction, value)| {
                    let Operation::OpenDream {
                        opcode: 0x1e | 0x0d,
                        inputs,
                        output_count: 1,
                        ..
                    } = &value.operation
                    else {
                        return None;
                    };
                    if inputs.len() % 2 != 0 {
                        return None;
                    }
                    Some((
                        states[&FullStatePosition::Instruction {
                            block: block.id.0,
                            instruction,
                        }],
                        ResolvedCreateListSite {
                            inputs: inputs.iter().map(|value| value.0 as usize).collect(),
                            result: value.result?.0 as usize,
                        },
                    ))
                })
        })
        .collect::<BTreeMap<_, _>>();
    let resolved_reference_stores = procedure
        .blocks
        .iter()
        .flat_map(|block| {
            block
                .instructions
                .iter()
                .enumerate()
                .filter_map(move |(instruction, value)| {
                    let Operation::OpenDream {
                        opcode: 0x85,
                        operands,
                        inputs,
                        output_count: 0,
                    } = &value.operation
                    else {
                        return None;
                    };
                    let (kind, payload) = operands.iter().find_map(|operand| match operand {
                        OpenDreamOperand::Reference { kind, payload } => Some((*kind, *payload)),
                        _ => None,
                    })?;
                    if inputs.is_empty() {
                        return None;
                    }
                    Some((
                        states[&FullStatePosition::Instruction {
                            block: block.id.0,
                            instruction,
                        }],
                        ResolvedReferenceStoreSite {
                            kind,
                            payload,
                            inputs: inputs.iter().map(|value| value.0 as usize).collect(),
                        },
                    ))
                })
        })
        .collect::<BTreeMap<_, _>>();
    let resolved_reference_appends = procedure
        .blocks
        .iter()
        .flat_map(|block| {
            block
                .instructions
                .iter()
                .enumerate()
                .filter_map(move |(instruction, value)| {
                    let Operation::OpenDream {
                        opcode: 0x84,
                        operands,
                        inputs,
                        output_count: 0,
                    } = &value.operation
                    else {
                        return None;
                    };
                    let (kind, payload) = operands.iter().find_map(|operand| match operand {
                        OpenDreamOperand::Reference { kind, payload } => Some((*kind, *payload)),
                        _ => None,
                    })?;
                    if inputs.is_empty() {
                        return None;
                    }
                    Some((
                        states[&FullStatePosition::Instruction {
                            block: block.id.0,
                            instruction,
                        }],
                        ResolvedReferenceStoreSite {
                            kind,
                            payload,
                            inputs: inputs.iter().map(|value| value.0 as usize).collect(),
                        },
                    ))
                })
        })
        .collect::<BTreeMap<_, _>>();
    let resolved_global_vars = procedure
        .blocks
        .iter()
        .flat_map(|block| {
            block
                .instructions
                .iter()
                .enumerate()
                .filter_map(move |(instruction, value)| {
                    let Operation::OpenDream {
                        opcode: 0x5f,
                        output_count: 1,
                        ..
                    } = &value.operation
                    else {
                        return None;
                    };
                    Some((
                        states[&FullStatePosition::Instruction {
                            block: block.id.0,
                            instruction,
                        }],
                        value.result?.0 as usize,
                    ))
                })
        })
        .collect::<BTreeMap<_, _>>();
    let resolved_picks = procedure
        .blocks
        .iter()
        .flat_map(|block| {
            block
                .instructions
                .iter()
                .enumerate()
                .filter_map(move |(instruction, value)| {
                    let Operation::OpenDream {
                        opcode: 0x54,
                        inputs,
                        output_count: 1,
                        ..
                    } = &value.operation
                    else {
                        return None;
                    };
                    if inputs.is_empty() {
                        return None;
                    }
                    Some((
                        states[&FullStatePosition::Instruction {
                            block: block.id.0,
                            instruction,
                        }],
                        ResolvedCreateListSite {
                            inputs: inputs.iter().map(|value| value.0 as usize).collect(),
                            result: value.result?.0 as usize,
                        },
                    ))
                })
        })
        .collect::<BTreeMap<_, _>>();
    let resolved_index_dereferences = procedure
        .blocks
        .iter()
        .flat_map(|block| {
            block
                .instructions
                .iter()
                .enumerate()
                .filter_map(move |(instruction, value)| {
                    let Operation::OpenDream {
                        opcode: 0x69,
                        inputs,
                        output_count: 1,
                        ..
                    } = &value.operation
                    else {
                        return None;
                    };
                    if inputs.len() != 2 {
                        return None;
                    }
                    Some((
                        states[&FullStatePosition::Instruction {
                            block: block.id.0,
                            instruction,
                        }],
                        ResolvedCreateListSite {
                            inputs: inputs.iter().map(|value| value.0 as usize).collect(),
                            result: value.result?.0 as usize,
                        },
                    ))
                })
        })
        .collect::<BTreeMap<_, _>>();
    let resolved_local_loads = procedure
        .blocks
        .iter()
        .flat_map(|block| {
            block
                .instructions
                .iter()
                .enumerate()
                .filter_map(move |(instruction, value)| {
                    let Operation::Load {
                        place: Place::Local(local),
                    } = &value.operation
                    else {
                        return None;
                    };
                    Some((
                        states[&FullStatePosition::Instruction {
                            block: block.id.0,
                            instruction,
                        }],
                        (usize::from(*local), value.result?.0 as usize),
                    ))
                })
        })
        .collect::<BTreeMap<_, _>>();
    let resolved_local_stores = procedure
        .blocks
        .iter()
        .flat_map(|block| {
            block
                .instructions
                .iter()
                .enumerate()
                .filter_map(move |(instruction, value)| {
                    let Operation::Store {
                        place: Place::Local(local),
                        value,
                    } = &value.operation
                    else {
                        return None;
                    };
                    Some((
                        states[&FullStatePosition::Instruction {
                            block: block.id.0,
                            instruction,
                        }],
                        (usize::from(*local), value.0 as usize),
                    ))
                })
        })
        .collect::<BTreeMap<_, _>>();
    let direct_spills = direct_results
        .values()
        .copied()
        .chain(
            edge_transfers
                .values()
                .flat_map(|transfers| transfers.iter().map(|(target, _)| *target)),
        )
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let direct_locals: Vec<usize> = direct_local_stores
        .values()
        .map(|(local, _, _)| *local)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let resident_root_slots = direct_bulk_references
        .values()
        .flat_map(|(outputs, _)| outputs.iter().map(|(result, _)| *result))
        .chain(direct_bulk_references.values().flat_map(|(outputs, _)| {
            outputs.iter().filter_map(|(_, source)| match source {
                DirectBulkReferenceSource::Local(local) => Some(local_slot_base + *local),
                _ => None,
            })
        }))
        .chain(direct_locals.iter().map(|local| local_slot_base + *local))
        .chain(direct_global_loads.values().map(|(result, _, _)| *result))
        .chain(direct_field_loads.values().map(|(result, _, _, _)| *result))
        .chain(direct_index_loads.values().map(|(result, _, _, _)| *result))
        .chain(
            direct_list_contains
                .values()
                .map(|(result, _, _, _)| *result),
        )
        .chain(direct_lengths.values().map(|(result, _, _)| *result))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let direct_argument_sources = direct_arguments
        .values()
        .map(|(result, argument, _)| (*result, *argument))
        .collect();
    let direct_return_value_sources = direct_return_tuple_projections
        .iter()
        .filter_map(
            |(state, (result, _, _))| match positions_by_state.get(state) {
                Some(FullStatePosition::Instruction { block, .. }) => Some((*block, *result)),
                _ => None,
            },
        )
        .chain(
            direct_terminal_return_value_loads
                .iter()
                .filter_map(|(state, result)| match positions_by_state.get(state) {
                    Some(FullStatePosition::Instruction { block, .. }) => Some((*block, *result)),
                    _ => None,
                }),
        )
        .collect();
    let directly_lowered = direct_results
        .keys()
        .copied()
        .chain(direct_return_tuple_loads.keys().copied())
        .chain(guarded_tuple_projections.keys().copied())
        .chain(direct_terminal_return_value_loads.keys().copied())
        .chain(direct_jumps.keys().copied())
        .chain(direct_local_stores.keys().copied())
        .chain(direct_global_stores.keys().copied())
        .chain(direct_field_stores.keys().copied())
        .chain(direct_index_stores.keys().copied())
        .chain(direct_branches.keys().copied())
        .chain(runtime_branches.keys().copied())
        .chain(direct_returns.keys().copied())
        .collect::<BTreeSet<_>>();
    let host_requests = positions
        .iter()
        .filter(|(state, _)| !directly_lowered.contains(state))
        .map(|(state, position)| {
            let request = match position {
                FullStatePosition::Instruction { block, instruction } => NativeHostRequest {
                    block: *block,
                    instruction: *instruction,
                    terminator: false,
                },
                FullStatePosition::Terminator { block } => NativeHostRequest {
                    block: *block,
                    instruction: 0,
                    terminator: true,
                },
            };
            (*state, request)
        })
        .collect();
    let entry_state = states
        .get(&FullStatePosition::Instruction {
            block: procedure.entry.0,
            instruction: 0,
        })
        .or_else(|| {
            states.get(&FullStatePosition::Terminator {
                block: procedure.entry.0,
            })
        })
        .copied()
        .unwrap_or(0);
    let mut runtime_sites = vec![FullRuntimeSite::default(); positions.len() + 1];
    for (&state, &position) in &positions {
        let (block, instruction) = match position {
            FullStatePosition::Instruction { block, instruction } => {
                (block, u32::try_from(instruction).unwrap_or(u32::MAX))
            }
            FullStatePosition::Terminator { block } => (block, u32::MAX),
        };
        let block_index = procedure
            .blocks
            .iter()
            .position(|candidate| candidate.id.0 == block)
            .expect("full-native site references a verified block");
        let helper_slot = if resolved_local_loads.contains_key(&state) {
            NATIVE_HELPER_DIRECT_LOAD_LOCAL
        } else if resolved_local_stores.contains_key(&state) {
            NATIVE_HELPER_DIRECT_STORE_LOCAL
        } else if resolved_index_dereferences.contains_key(&state) {
            NATIVE_HELPER_DIRECT_DEREFERENCE_INDEX
        } else if resolved_picks.contains_key(&state) {
            NATIVE_HELPER_DIRECT_PICK
        } else if resolved_global_vars.contains_key(&state) {
            NATIVE_HELPER_DIRECT_GLOBAL_VARS
        } else if resolved_reference_appends.contains_key(&state) {
            NATIVE_HELPER_DIRECT_APPEND_REFERENCE
        } else if resolved_reference_stores.contains_key(&state) {
            NATIVE_HELPER_DIRECT_STORE_REFERENCE
        } else if resolved_associative_lists.contains_key(&state) {
            NATIVE_HELPER_DIRECT_CREATE_ASSOC_LIST
        } else if resolved_initial_fields.contains_key(&state) {
            NATIVE_HELPER_DIRECT_INITIAL_FIELD
        } else if resolved_create_objects.contains_key(&state) {
            NATIVE_HELPER_DIRECT_CREATE_OBJECT
        } else if resolved_create_lists.contains_key(&state) {
            NATIVE_HELPER_DIRECT_CREATE_LIST
        } else if resolved_dereferences.contains_key(&state) {
            NATIVE_HELPER_DIRECT_DEREFERENCE_FIELD
        } else {
            resolved_enumerators.get(&state).map_or_else(
                || full_runtime_helper_slot(procedure, position),
                |site| {
                    if site.destinations.len() == 2 {
                        NATIVE_HELPER_DIRECT_ENUMERATE_ASSOC
                    } else {
                        NATIVE_HELPER_DIRECT_ENUMERATE
                    }
                },
            )
        };
        runtime_sites[state as usize] = FullRuntimeSite {
            helper_slot: u32::try_from(helper_slot).expect("native helper table fits u32"),
            block,
            block_index: u32::try_from(block_index).expect("block index fits u32"),
            instruction,
        };
    }
    let block_entry_states = procedure
        .blocks
        .iter()
        .map(|block| {
            let position = if block.instructions.is_empty() {
                FullStatePosition::Terminator { block: block.id.0 }
            } else {
                FullStatePosition::Instruction {
                    block: block.id.0,
                    instruction: 0,
                }
            };
            (block.id.0, states[&position])
        })
        .collect();
    Ok(PendingFullResumableCode {
        function_id,
        runtime_sites,
        block_entry_states,
        arity: procedure.argument_count,
        entry_state,
        instruction_results,
        sequential_successors,
        direct_results,
        direct_returns,
        edge_transfers,
        resolved_enumerators,
        resolved_dereferences,
        resolved_create_lists,
        resolved_create_objects,
        resolved_initial_fields,
        resolved_associative_lists,
        resolved_reference_stores,
        resolved_reference_appends,
        resolved_global_vars,
        resolved_picks,
        resolved_index_dereferences,
        resolved_local_loads,
        resolved_local_stores,
        direct_argument_sources,
        direct_return_value_sources,
        direct_local_stores: direct_local_stores
            .iter()
            .map(|(state, (local, source, _))| (*state, (*local, *source)))
            .collect(),
        direct_local_sources: direct_local_loads
            .values()
            .map(|(result, local, _)| (*result, *local))
            .collect(),
        direct_spills,
        direct_locals,
        resident_root_slots,
        safepoint_states,
        host_requests,
        direct_slot_count,
        argument_tag_base,
        local_slot_base,
        return_value_slot,
        local_count: usize::from(procedure.local_count),
        direct_state_count,
    })
}

fn full_constant_parts(value: &ConstantValue, empty_string_ids: &BTreeSet<u32>) -> (f64, u8) {
    match value {
        ConstantValue::Null => (0.0, TAG_NULL),
        ConstantValue::Number(value) => (f64::from(*value), TAG_NUMBER),
        ConstantValue::String(value) if empty_string_ids.contains(value) => {
            (f64::from(*value), TAG_EMPTY_STRING)
        }
        ConstantValue::String(value) => (f64::from(*value), TAG_STRING),
        ConstantValue::Type(value) => (f64::from(*value), TAG_TYPE),
        ConstantValue::Resource(value) => (f64::from(*value), TAG_RESOURCE),
        ConstantValue::Procedure(value) => (f64::from(*value), TAG_PROCEDURE),
    }
}

fn compile_entry_region(
    module: &mut JITModule,
    procedure: &Procedure,
) -> Result<Option<PendingResumableCode>, JitError> {
    let Some(block) = procedure
        .blocks
        .iter()
        .find(|block| block.id == procedure.entry)
    else {
        return Ok(None);
    };
    if !block.parameters.is_empty() || block.exception.is_some() {
        return Ok(None);
    }
    let prefix_len = block
        .instructions
        .iter()
        .take_while(|instruction| {
            region_operation_supported(&instruction.operation, procedure.argument_count)
        })
        .count();
    // Even a one-instruction prefix is useful once the procedure continues
    // through a semantic runtime boundary: it establishes the same exact
    // spill/deoptimization contract used by larger mixed MIR/native bodies.
    // Hotness policy belongs above this correctness tier; rejecting a valid
    // singleton here permanently prevents profile-guided promotion later.
    if prefix_len == 0 || prefix_len == block.instructions.len() {
        return Ok(None);
    }
    let pointer_type = module.target_config().pointer_type();
    let mut context = module.make_context();
    for _ in 0..6 {
        context
            .func
            .signature
            .params
            .push(AbiParam::new(pointer_type));
    }
    context
        .func
        .signature
        .returns
        .push(AbiParam::new(types::I32));
    let function_id = module.declare_function(
        &format!("dm_region_proc_{}", procedure.id),
        Linkage::Local,
        &context.func.signature,
    )?;
    let mut builder_context = FunctionBuilderContext::new();
    let mut function = FunctionBuilder::new(&mut context.func, &mut builder_context);
    let entry = function.create_block();
    function.append_block_params_for_function_params(entry);
    function.switch_to_block(entry);
    function.seal_block(entry);
    let params = function.block_params(entry).to_vec();
    let (argument_base, state_ptr, slots_ptr, tags_ptr) =
        (params[0], params[1], params[2], params[3]);
    let value_slot_count = block
        .instructions
        .iter()
        .take(prefix_len)
        .filter_map(|instruction| instruction.result)
        .map(|value| value.0 as usize + 1)
        .max()
        .unwrap_or(0);
    let argument_tag_base = value_slot_count;
    let mut values = BTreeMap::new();
    for instruction in block.instructions.iter().take(prefix_len) {
        let Some(result) = instruction.result else {
            return Ok(None);
        };
        let value = match &instruction.operation {
            Operation::Constant {
                value: ConstantValue::Number(value),
            } => function.ins().f64const(f64::from(*value)),
            Operation::Load {
                place: Place::Argument(index),
            } => function.ins().load(
                types::F64,
                MemFlags::trusted(),
                argument_base,
                i32::from(*index) * 8,
            ),
            Operation::Binary {
                operation,
                lhs,
                rhs,
            } => {
                let (Some(lhs), Some(rhs)) = (values.get(lhs).copied(), values.get(rhs).copied())
                else {
                    return Ok(None);
                };
                match operation {
                    BinaryOperation::Add => function.ins().fadd(lhs, rhs),
                    BinaryOperation::Subtract => function.ins().fsub(lhs, rhs),
                    BinaryOperation::Multiply => function.ins().fmul(lhs, rhs),
                    BinaryOperation::Equal
                    | BinaryOperation::NotEqual
                    | BinaryOperation::Less
                    | BinaryOperation::LessEqual
                    | BinaryOperation::Greater
                    | BinaryOperation::GreaterEqual => {
                        lower_numeric_comparison(&mut function, *operation, lhs, rhs)
                    }
                    _ => return Ok(None),
                }
            }
            Operation::Unary { operation, value } => {
                let Some(value) = values.get(value).copied() else {
                    return Ok(None);
                };
                if !numeric_unary_supported(*operation) {
                    return Ok(None);
                }
                lower_numeric_unary(&mut function, *operation, value)
            }
            _ => return Ok(None),
        };
        values.insert(result, value);
        let offset =
            i32::try_from(result.0.saturating_mul(8)).map_err(|_| JitError::Ineligible {
                procedure: procedure.id,
                reason: "native region spill offset exceeds Cranelift addressing".into(),
            })?;
        function
            .ins()
            .store(MemFlags::trusted(), value, slots_ptr, offset);
        let tag = if let Operation::Load {
            place: Place::Argument(index),
        } = instruction.operation
        {
            function.ins().load(
                types::I8,
                MemFlags::trusted(),
                tags_ptr,
                i32::try_from(argument_tag_base + usize::from(index)).map_err(|_| {
                    JitError::Ineligible {
                        procedure: procedure.id,
                        reason: "native entry argument tag offset exceeds addressing".into(),
                    }
                })?,
            )
        } else {
            function.ins().iconst(types::I8, i64::from(TAG_NUMBER))
        };
        function.ins().store(
            MemFlags::trusted(),
            tag,
            tags_ptr,
            i32::try_from(result.0).map_err(|_| JitError::Ineligible {
                procedure: procedure.id,
                reason: "native entry spill tag offset exceeds addressing".into(),
            })?,
        );
    }
    let state = function
        .ins()
        .iconst(types::I32, i64::from(procedure.entry.0));
    function
        .ins()
        .store(MemFlags::trusted(), state, state_ptr, 0);
    let deopt = function.ins().iconst(types::I32, 2);
    function.ins().return_(&[deopt]);
    function.finalize();
    module.define_function(function_id, &mut context)?;
    module.clear_context(&mut context);
    let slot_count = value_slot_count + usize::from(procedure.argument_count);
    Ok(Some(PendingResumableCode {
        function_id,
        arity: procedure.argument_count,
        slot_count,
        entry_state: procedure.entry.0,
        return_kind: ReturnKind::Number,
        deopt_instruction: Some(prefix_len),
        host_request_instruction: None,
        guard_deopt_instruction: None,
        guard_valid_spills: Vec::new(),
        fuel_cost: prefix_len,
        valid_spills_by_state: BTreeMap::from([(
            procedure.entry.0,
            values.keys().map(|value| value.0 as usize).collect(),
        )]),
        required_spills: Vec::new(),
        required_tag_spills: Vec::new(),
        required_arguments: Vec::new(),
        argument_tag_base: Some(argument_tag_base),
        local_slot_base: None,
        local_count: 0,
        written_locals: Vec::new(),
    }))
}

fn compile_reentry_regions(
    module: &mut JITModule,
    procedure: &Procedure,
    modulus_function: FuncId,
) -> Result<(Vec<((u32, u32, usize), PendingResumableCode)>, usize), JitError> {
    const MAX_REGION_INSTRUCTIONS: usize = 4096;
    let inferred = infer_value_kinds(procedure);
    // Dynamic arguments retain their DM tag in a parallel slot range. Numeric
    // operations may consume only the payload, but any value spilled across a
    // region boundary must preserve null separately from numeric zero.
    let payload_only_dynamic_arguments = procedure
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .filter(|instruction| {
            matches!(
                instruction.operation,
                Operation::Load {
                    place: Place::Argument(_)
                }
            ) && !matches!(instruction.result_type, Some(ValueType::Number))
        })
        .filter_map(|instruction| instruction.result)
        .collect::<BTreeSet<_>>();
    let value_slot_count =
        procedure
            .blocks
            .iter()
            .flat_map(|block| {
                block
                    .parameters
                    .iter()
                    .map(|parameter| parameter.value.0 as usize + 1)
                    .chain(block.instructions.iter().filter_map(|instruction| {
                        instruction.result.map(|value| value.0 as usize + 1)
                    }))
            })
            .max()
            .unwrap_or(0);
    let argument_tag_base = value_slot_count + usize::from(procedure.local_count);
    let slot_count = argument_tag_base + usize::from(procedure.argument_count);
    let mut compiled = Vec::new();
    // Cranelift function creation dominates whole-program compilation when a
    // large DM program alternates a semantic operation with isolated numeric
    // instructions. Keep all intervals that can amortize native dispatch. If
    // the procedure has no such interval, retain one singleton as a profiling
    // and native-coverage foothold rather than emitting hundreds of equivalent
    // one-instruction functions.
    let mut profitable_starts = BTreeSet::new();
    let mut singleton_fallback = None;
    for block in &procedure.blocks {
        if block.exception.is_some() {
            continue;
        }
        let mut cursor = 0;
        while cursor < block.instructions.len() {
            while cursor < block.instructions.len()
                && !reentry_operation_supported(
                    &block.instructions[cursor],
                    &inferred,
                    &payload_only_dynamic_arguments,
                )
            {
                cursor += 1;
            }
            let mut interval_end = (cursor..block.instructions.len())
                .find(|index| {
                    !reentry_operation_supported(
                        &block.instructions[*index],
                        &inferred,
                        &payload_only_dynamic_arguments,
                    )
                })
                .unwrap_or(block.instructions.len());
            let ended_at_guard = if let Some(guard) = (cursor..interval_end).find(|index| {
                matches!(
                    block.instructions[*index].operation,
                    Operation::Binary {
                        operation: BinaryOperation::Divide | BinaryOperation::Modulus,
                        ..
                    }
                )
            }) {
                interval_end = guard + 1;
                true
            } else {
                false
            };
            let ended_at_chunk =
                !ended_at_guard && interval_end.saturating_sub(cursor) > MAX_REGION_INSTRUCTIONS;
            if ended_at_chunk {
                interval_end = cursor + MAX_REGION_INSTRUCTIONS;
            }
            if interval_end > cursor && !(block.id == procedure.entry && cursor == 0) {
                let key = (block.id.0, cursor);
                if interval_end - cursor >= 2 {
                    profitable_starts.insert(key);
                } else if singleton_fallback.is_none() {
                    singleton_fallback = Some(key);
                }
            }
            cursor = if ended_at_guard || ended_at_chunk {
                interval_end
            } else {
                interval_end.saturating_add(1)
            };
        }
    }
    if profitable_starts.is_empty() {
        profitable_starts.extend(singleton_fallback);
    }
    let mut skipped_unprofitable = 0;
    for block in &procedure.blocks {
        if block.exception.is_some() {
            continue;
        }
        let mut start = 0;
        while start < block.instructions.len() {
            while start < block.instructions.len()
                && !reentry_operation_supported(
                    &block.instructions[start],
                    &inferred,
                    &payload_only_dynamic_arguments,
                )
            {
                start += 1;
            }
            let mut end = (start..block.instructions.len())
                .find(|index| {
                    !reentry_operation_supported(
                        &block.instructions[*index],
                        &inferred,
                        &payload_only_dynamic_arguments,
                    )
                })
                .unwrap_or(block.instructions.len());
            // A guarded arithmetic operation terminates its interval. This
            // lets its failure refund exactly that one precharged instruction
            // before MIR replays it and raises the semantic division error.
            let ended_at_guard = if let Some(guard) = (start..end).find(|index| {
                matches!(
                    block.instructions[*index].operation,
                    Operation::Binary {
                        operation: BinaryOperation::Divide | BinaryOperation::Modulus,
                        ..
                    }
                )
            }) {
                end = guard + 1;
                true
            } else {
                false
            };
            let ended_at_chunk =
                !ended_at_guard && end.saturating_sub(start) > MAX_REGION_INSTRUCTIONS;
            if ended_at_chunk {
                end = start + MAX_REGION_INSTRUCTIONS;
            }
            // Keep singleton intervals around semantic operations.  The ECS
            // executes the unsupported operation with the canonical MIR
            // implementation and immediately re-enters the next interval.
            // This is the fail-closed mixed-region path for fields, globals,
            // and lists until a semantic helper is promoted to a direct host
            // request.  Runtime profiling can decide whether invoking such a
            // small interval is profitable; lowering must retain the option.
            if end == start || (block.id == procedure.entry && start == 0) {
                start = if ended_at_guard || ended_at_chunk {
                    end
                } else {
                    end.saturating_add(1)
                };
                continue;
            }
            if end - start == 1 && !profitable_starts.contains(&(block.id.0, start)) {
                skipped_unprofitable += 1;
                start = if ended_at_guard || ended_at_chunk {
                    end
                } else {
                    end.saturating_add(1)
                };
                continue;
            }
            let host_request_instruction = (!ended_at_guard && !ended_at_chunk)
                .then(|| block.instructions.get(end))
                .flatten()
                .filter(|instruction| host_request_operation_supported(&instruction.operation))
                .map(|_| end);
            let pointer_type = module.target_config().pointer_type();
            let mut context = module.make_context();
            for _ in 0..6 {
                context
                    .func
                    .signature
                    .params
                    .push(AbiParam::new(pointer_type));
            }
            context
                .func
                .signature
                .returns
                .push(AbiParam::new(types::I32));
            let function_id = module.declare_function(
                &format!("dm_region_proc_{}_{}_{}", procedure.id, block.id.0, start),
                Linkage::Local,
                &context.func.signature,
            )?;
            let mut builder_context = FunctionBuilderContext::new();
            let mut function = FunctionBuilder::new(&mut context.func, &mut builder_context);
            let entry = function.create_block();
            function.append_block_params_for_function_params(entry);
            function.switch_to_block(entry);
            function.seal_block(entry);
            let params = function.block_params(entry).to_vec();
            let (argument_base, state_ptr, slots_ptr, tags_ptr, fuel_ptr, result_ptr) = (
                params[0], params[1], params[2], params[3], params[4], params[5],
            );
            let modulus_ref = module.declare_func_in_func(modulus_function, function.func);
            let mut values = BTreeMap::new();
            let mut required_spills = std::collections::BTreeSet::new();
            let mut required_tag_spills = std::collections::BTreeSet::new();
            let mut required_arguments = std::collections::BTreeSet::new();
            let mut written_locals = std::collections::BTreeSet::new();
            let mut guard_deopt_instruction = None;
            let mut guard_valid_spills = Vec::new();
            for (relative_index, instruction) in block.instructions[start..end].iter().enumerate() {
                if let Operation::Load {
                    place: Place::Argument(index),
                } = instruction.operation
                {
                    required_arguments.insert(usize::from(index));
                }
                if let Operation::Unary { operation, value } = instruction.operation
                    && matches!(
                        operation,
                        UnaryOperation::IsNull | UnaryOperation::BooleanNot
                    )
                    && !inferred.contains_key(&value)
                {
                    required_tag_spills.insert(value.0 as usize);
                }
                let dynamically_tagged_truthiness = matches!(
                    instruction.operation,
                    Operation::Unary {
                        operation: UnaryOperation::BooleanNot,
                        value
                    } if !inferred.contains_key(&value)
                );
                for input in jit_operation_values(&instruction.operation) {
                    if !values.contains_key(&input) && !dynamically_tagged_truthiness {
                        required_spills.insert(input.0 as usize);
                    }
                }
                if let Operation::Load {
                    place: Place::Local(index),
                } = instruction.operation
                {
                    required_spills.insert(value_slot_count + usize::from(index));
                }
                if let Operation::Store {
                    place: Place::Local(index),
                    value,
                } = instruction.operation
                {
                    written_locals.insert(usize::from(index));
                    let source = value;
                    let lowered =
                        region_value(&mut function, &mut values, slots_ptr, source, &inferred)?;
                    let offset =
                        i32::try_from((value_slot_count + usize::from(index)).saturating_mul(8))
                            .map_err(|_| JitError::Ineligible {
                                procedure: procedure.id,
                                reason: "native region local offset exceeds addressing".into(),
                            })?;
                    function
                        .ins()
                        .store(MemFlags::trusted(), lowered, slots_ptr, offset);
                    let tag = match inferred.get(&source) {
                        Some(ReturnKind::Null) => TAG_NULL,
                        _ => TAG_NUMBER,
                    };
                    let tag_value = function.ins().iconst(types::I8, i64::from(tag));
                    let tag_offset =
                        i32::try_from(value_slot_count + usize::from(index)).map_err(|_| {
                            JitError::Ineligible {
                                procedure: procedure.id,
                                reason: "native region local tag offset exceeds addressing".into(),
                            }
                        })?;
                    function
                        .ins()
                        .store(MemFlags::trusted(), tag_value, tags_ptr, tag_offset);
                    continue;
                }
                let Some(result) = instruction.result else {
                    return Ok((compiled, skipped_unprofitable));
                };
                let value = if let Operation::Binary {
                    operation: operation @ (BinaryOperation::Divide | BinaryOperation::Modulus),
                    lhs,
                    rhs,
                } = &instruction.operation
                {
                    let lhs = region_value(&mut function, &mut values, slots_ptr, *lhs, &inferred)?;
                    let rhs = region_value(&mut function, &mut values, slots_ptr, *rhs, &inferred)?;
                    guard_deopt_instruction = Some(start + relative_index);
                    guard_valid_spills = block.instructions[start..start + relative_index]
                        .iter()
                        .filter_map(|instruction| instruction.result.map(|value| value.0 as usize))
                        .collect();
                    let failed = function.create_block();
                    let passed = function.create_block();
                    let zero = function.ins().f64const(0.0);
                    let is_zero = function.ins().fcmp(FloatCC::Equal, rhs, zero);
                    function.ins().brif(is_zero, failed, &[], passed, &[]);
                    function.switch_to_block(failed);
                    function.seal_block(failed);
                    let state = function.ins().iconst(types::I32, i64::from(block.id.0));
                    function
                        .ins()
                        .store(MemFlags::trusted(), state, state_ptr, 0);
                    let fuel = function
                        .ins()
                        .load(pointer_type, MemFlags::trusted(), fuel_ptr, 0);
                    let refunded = function.ins().iadd_imm(fuel, 1);
                    function
                        .ins()
                        .store(MemFlags::trusted(), refunded, fuel_ptr, 0);
                    let status = function.ins().iconst(types::I32, 3);
                    function.ins().return_(&[status]);
                    function.switch_to_block(passed);
                    function.seal_block(passed);
                    match operation {
                        BinaryOperation::Divide => function.ins().fdiv(lhs, rhs),
                        BinaryOperation::Modulus => {
                            let call = function.ins().call(modulus_ref, &[lhs, rhs]);
                            function.inst_results(call)[0]
                        }
                        _ => unreachable!(),
                    }
                } else {
                    lower_region_operation(
                        &mut function,
                        &instruction.operation,
                        &mut values,
                        argument_base,
                        slots_ptr,
                        tags_ptr,
                        &inferred,
                        value_slot_count,
                    )?
                };
                values.insert(result, value);
                let offset = i32::try_from(result.0.saturating_mul(8)).map_err(|_| {
                    JitError::Ineligible {
                        procedure: procedure.id,
                        reason: "native region spill offset exceeds Cranelift addressing".into(),
                    }
                })?;
                function
                    .ins()
                    .store(MemFlags::trusted(), value, slots_ptr, offset);
                let tag_offset = i32::try_from(result.0).map_err(|_| JitError::Ineligible {
                    procedure: procedure.id,
                    reason: "native region tag offset exceeds Cranelift addressing".into(),
                })?;
                let result_tag = if let Operation::Load {
                    place: Place::Argument(index),
                } = instruction.operation
                {
                    let argument_tag_offset = i32::try_from(argument_tag_base + usize::from(index))
                        .map_err(|_| JitError::Ineligible {
                            procedure: procedure.id,
                            reason: "native region argument tag offset exceeds addressing".into(),
                        })?;
                    function.ins().load(
                        types::I8,
                        MemFlags::trusted(),
                        tags_ptr,
                        argument_tag_offset,
                    )
                } else {
                    let tag = inferred
                        .get(&result)
                        .copied()
                        .map(return_kind_tag)
                        .unwrap_or(TAG_NUMBER);
                    function.ins().iconst(types::I8, i64::from(tag))
                };
                function
                    .ins()
                    .store(MemFlags::trusted(), result_tag, tags_ptr, tag_offset);
            }
            let completes = end == block.instructions.len()
                && matches!(block.terminator, Terminator::Return { .. })
                && matches!(
                    inferred.get(value_id(&block.terminator)),
                    Some(ReturnKind::Number | ReturnKind::Null)
                );
            if completes {
                let Terminator::Return { value } = block.terminator else {
                    unreachable!()
                };
                if !values.contains_key(&value) {
                    required_spills.insert(value.0 as usize);
                }
                let value = region_value(&mut function, &mut values, slots_ptr, value, &inferred)?;
                function
                    .ins()
                    .store(MemFlags::trusted(), value, result_ptr, 0);
                let status = function.ins().iconst(types::I32, 0);
                function.ins().return_(&[status]);
            } else {
                let state = function.ins().iconst(types::I32, i64::from(block.id.0));
                function
                    .ins()
                    .store(MemFlags::trusted(), state, state_ptr, 0);
                let status = function.ins().iconst(
                    types::I32,
                    if host_request_instruction.is_some() {
                        4
                    } else {
                        2
                    },
                );
                function.ins().return_(&[status]);
            }
            function.finalize();
            module.define_function(function_id, &mut context)?;
            module.clear_context(&mut context);
            let valid = block.instructions[start..end]
                .iter()
                .filter_map(|instruction| instruction.result.map(|value| value.0 as usize))
                .collect();
            compiled.push((
                (procedure.id, block.id.0, start),
                PendingResumableCode {
                    function_id,
                    arity: procedure.argument_count,
                    slot_count,
                    entry_state: block.id.0,
                    return_kind: if completes {
                        inferred
                            .get(value_id(&block.terminator))
                            .copied()
                            .unwrap_or(ReturnKind::Number)
                    } else {
                        ReturnKind::Number
                    },
                    deopt_instruction: (!completes).then_some(end),
                    host_request_instruction: (!completes)
                        .then_some(host_request_instruction)
                        .flatten(),
                    guard_deopt_instruction,
                    guard_valid_spills,
                    fuel_cost: end - start,
                    valid_spills_by_state: BTreeMap::from([(block.id.0, valid)]),
                    required_spills: required_spills.into_iter().collect(),
                    required_tag_spills: required_tag_spills.into_iter().collect(),
                    required_arguments: required_arguments.into_iter().collect(),
                    argument_tag_base: Some(argument_tag_base),
                    local_slot_base: Some(value_slot_count),
                    local_count: procedure.local_count,
                    written_locals: written_locals.into_iter().collect(),
                },
            ));
            start = if ended_at_guard || ended_at_chunk {
                end
            } else {
                end.saturating_add(1)
            };
        }
    }
    Ok((compiled, skipped_unprofitable))
}

fn reentry_operation_supported(
    instruction: &rustydream_ir::mir::Instruction,
    inferred: &BTreeMap<rustydream_ir::mir::ValueId, ReturnKind>,
    _payload_only_dynamic_arguments: &BTreeSet<rustydream_ir::mir::ValueId>,
) -> bool {
    let numeric = |value| {
        matches!(
            inferred.get(value),
            Some(ReturnKind::Number | ReturnKind::Null)
        )
    };
    match &instruction.operation {
        Operation::Constant {
            value:
                ConstantValue::Number(_)
                | ConstantValue::Null
                | ConstantValue::String(_)
                | ConstantValue::Type(_)
                | ConstantValue::Resource(_)
                | ConstantValue::Procedure(_),
        } => true,
        Operation::Load {
            place: Place::Argument(_),
        } => instruction.result.is_some(),
        Operation::Load {
            place: Place::Local(_),
        } => matches!(
            instruction.result.and_then(|result| inferred.get(&result)),
            Some(ReturnKind::Number | ReturnKind::Null)
        ),
        Operation::Binary {
            operation:
                BinaryOperation::Add
                | BinaryOperation::Subtract
                | BinaryOperation::Multiply
                | BinaryOperation::Divide
                | BinaryOperation::Modulus
                | BinaryOperation::Equal
                | BinaryOperation::NotEqual
                | BinaryOperation::Less
                | BinaryOperation::LessEqual
                | BinaryOperation::Greater
                | BinaryOperation::GreaterEqual,
            lhs,
            rhs,
        } => numeric(lhs) && numeric(rhs),
        Operation::Unary { operation, value } => {
            *operation == UnaryOperation::IsNull
                || *operation == UnaryOperation::BooleanNot
                || (numeric(value) && numeric_unary_supported(*operation))
        }
        Operation::Discard { value } => numeric(value),
        Operation::Store {
            place: Place::Local(_),
            value,
        } => numeric(value),
        _ => false,
    }
}

/// Operations whose semantics require VM-owned state. Native code never calls
/// into `EcsVm` for these: it publishes a request boundary and returns, so
/// Bevy entities, reference-counted lists, and errors remain entirely owned by
/// the canonical interpreter implementation.
fn host_request_operation_supported(operation: &Operation) -> bool {
    // Every verified MIR operation has a canonical ECS implementation. The
    // native state machine may therefore publish any operation it cannot yet
    // lower directly as a semantic request without falling out of native
    // control or weakening correctness. Specialized helpers are an
    // optimization of this complete protocol, not a coverage requirement.
    let _ = operation;
    true
}

fn jit_operation_values(operation: &Operation) -> Vec<rustydream_ir::mir::ValueId> {
    match operation {
        Operation::Binary { lhs, rhs, .. } => vec![*lhs, *rhs],
        Operation::Unary {
            operation: UnaryOperation::IsNull,
            ..
        } => Vec::new(),
        Operation::Unary { value, .. } => vec![*value],
        Operation::Discard { value } => vec![*value],
        Operation::Store { value, .. } => vec![*value],
        _ => Vec::new(),
    }
}

fn region_value(
    function: &mut FunctionBuilder<'_>,
    values: &mut BTreeMap<rustydream_ir::mir::ValueId, cranelift_codegen::ir::Value>,
    slots_ptr: cranelift_codegen::ir::Value,
    id: rustydream_ir::mir::ValueId,
    inferred: &BTreeMap<rustydream_ir::mir::ValueId, ReturnKind>,
) -> Result<cranelift_codegen::ir::Value, JitError> {
    if !matches!(
        inferred.get(&id),
        Some(ReturnKind::Number | ReturnKind::Null)
    ) {
        return Err(JitError::Ineligible {
            procedure: 0,
            reason: "non-numeric native region live-in".into(),
        });
    }
    if let Some(value) = values.get(&id) {
        return Ok(*value);
    }
    let offset = i32::try_from(id.0.saturating_mul(8)).map_err(|_| JitError::Ineligible {
        procedure: 0,
        reason: "native region live-in offset exceeds addressing".into(),
    })?;
    let value = function
        .ins()
        .load(types::F64, MemFlags::trusted(), slots_ptr, offset);
    values.insert(id, value);
    Ok(value)
}

fn region_value_untyped(
    function: &mut FunctionBuilder<'_>,
    values: &mut BTreeMap<rustydream_ir::mir::ValueId, cranelift_codegen::ir::Value>,
    slots_ptr: cranelift_codegen::ir::Value,
    id: rustydream_ir::mir::ValueId,
) -> Result<cranelift_codegen::ir::Value, JitError> {
    if let Some(value) = values.get(&id) {
        return Ok(*value);
    }
    let offset = i32::try_from(id.0.saturating_mul(8)).map_err(|_| JitError::Ineligible {
        procedure: 0,
        reason: "native region live-in offset exceeds addressing".into(),
    })?;
    let value = function
        .ins()
        .load(types::F64, MemFlags::trusted(), slots_ptr, offset);
    values.insert(id, value);
    Ok(value)
}

fn lower_region_operation(
    function: &mut FunctionBuilder<'_>,
    operation: &Operation,
    values: &mut BTreeMap<rustydream_ir::mir::ValueId, cranelift_codegen::ir::Value>,
    argument_base: cranelift_codegen::ir::Value,
    slots_ptr: cranelift_codegen::ir::Value,
    tags_ptr: cranelift_codegen::ir::Value,
    inferred: &BTreeMap<rustydream_ir::mir::ValueId, ReturnKind>,
    local_slot_base: usize,
) -> Result<cranelift_codegen::ir::Value, JitError> {
    Ok(match operation {
        Operation::Constant {
            value: ConstantValue::Number(value),
        } => function.ins().f64const(f64::from(*value)),
        Operation::Constant {
            value: ConstantValue::Null,
        } => function.ins().f64const(0.0),
        Operation::Constant {
            value:
                ConstantValue::String(id)
                | ConstantValue::Type(id)
                | ConstantValue::Resource(id)
                | ConstantValue::Procedure(id),
        } => function.ins().f64const(f64::from(*id)),
        Operation::Load {
            place: Place::Argument(index),
        } => function.ins().load(
            types::F64,
            MemFlags::trusted(),
            argument_base,
            i32::from(*index) * 8,
        ),
        Operation::Load {
            place: Place::Local(index),
        } => function.ins().load(
            types::F64,
            MemFlags::trusted(),
            slots_ptr,
            i32::try_from((local_slot_base + usize::from(*index)).saturating_mul(8)).map_err(
                |_| JitError::Ineligible {
                    procedure: 0,
                    reason: "native region local offset exceeds addressing".into(),
                },
            )?,
        ),
        Operation::Binary {
            operation,
            lhs,
            rhs,
        } => {
            let lhs = region_value(function, values, slots_ptr, *lhs, inferred)?;
            let rhs = region_value(function, values, slots_ptr, *rhs, inferred)?;
            match operation {
                BinaryOperation::Add => function.ins().fadd(lhs, rhs),
                BinaryOperation::Subtract => function.ins().fsub(lhs, rhs),
                BinaryOperation::Multiply => function.ins().fmul(lhs, rhs),
                BinaryOperation::Equal
                | BinaryOperation::NotEqual
                | BinaryOperation::Less
                | BinaryOperation::LessEqual
                | BinaryOperation::Greater
                | BinaryOperation::GreaterEqual => {
                    lower_numeric_comparison(function, *operation, lhs, rhs)
                }
                _ => unreachable!(),
            }
        }
        Operation::Unary { operation, value } => {
            if *operation == UnaryOperation::IsNull {
                if let Some(kind) = inferred.get(value) {
                    function
                        .ins()
                        .f64const(f64::from((*kind == ReturnKind::Null) as u8))
                } else {
                    let offset = i32::try_from(value.0).map_err(|_| JitError::Ineligible {
                        procedure: 0,
                        reason: "native region tag offset exceeds addressing".into(),
                    })?;
                    let tag = function
                        .ins()
                        .load(types::I8, MemFlags::trusted(), tags_ptr, offset);
                    let is_null = function
                        .ins()
                        .icmp_imm(IntCC::Equal, tag, i64::from(TAG_NULL));
                    let one = function.ins().f64const(1.0);
                    let zero = function.ins().f64const(0.0);
                    function.ins().select(is_null, one, zero)
                }
            } else if *operation == UnaryOperation::BooleanNot
                && !matches!(
                    inferred.get(value),
                    Some(ReturnKind::Number | ReturnKind::Null)
                )
            {
                let payload = region_value_untyped(function, values, slots_ptr, *value)?;
                let offset = i32::try_from(value.0).map_err(|_| JitError::Ineligible {
                    procedure: 0,
                    reason: "native region tag offset exceeds addressing".into(),
                })?;
                let tag = function
                    .ins()
                    .load(types::I8, MemFlags::trusted(), tags_ptr, offset);
                let is_null = function
                    .ins()
                    .icmp_imm(IntCC::Equal, tag, i64::from(TAG_NULL));
                let is_number = function
                    .ins()
                    .icmp_imm(IntCC::Equal, tag, i64::from(TAG_NUMBER));
                let is_empty_string =
                    function
                        .ins()
                        .icmp_imm(IntCC::Equal, tag, i64::from(TAG_EMPTY_STRING));
                let zero = function.ins().f64const(0.0);
                let payload_is_zero = function.ins().fcmp(FloatCC::Equal, payload, zero);
                let false_value = function.ins().f64const(0.0);
                let true_value = function.ins().f64const(1.0);
                let numeric_not = function
                    .ins()
                    .select(payload_is_zero, true_value, false_value);
                let non_null = function.ins().select(is_number, numeric_not, false_value);
                let falsey_tag = function.ins().bor(is_null, is_empty_string);
                function.ins().select(falsey_tag, true_value, non_null)
            } else {
                let value = region_value(function, values, slots_ptr, *value, inferred)?;
                lower_numeric_unary(function, *operation, value)
            }
        }
        Operation::Discard { value } => {
            region_value(function, values, slots_ptr, *value, inferred)?
        }
        _ => unreachable!(),
    })
}

fn region_operation_supported(operation: &Operation, argument_count: u16) -> bool {
    match operation {
        Operation::Constant {
            value: ConstantValue::Number(_),
        } => true,
        Operation::Load {
            place: Place::Argument(index),
        } => u16::from(*index) < argument_count,
        Operation::Binary {
            operation:
                BinaryOperation::Add
                | BinaryOperation::Subtract
                | BinaryOperation::Multiply
                | BinaryOperation::Equal
                | BinaryOperation::NotEqual
                | BinaryOperation::Less
                | BinaryOperation::LessEqual
                | BinaryOperation::Greater
                | BinaryOperation::GreaterEqual,
            ..
        } => true,
        Operation::Unary { operation, .. } => numeric_unary_supported(*operation),
        _ => false,
    }
}

fn compile_resumable_cfg(
    module: &mut JITModule,
    procedure: &Procedure,
) -> Result<Option<PendingResumableCode>, JitError> {
    let inferred = infer_value_kinds(procedure);
    let pointer_type = module.target_config().pointer_type();
    let mut context = module.make_context();
    for _ in 0..6 {
        context
            .func
            .signature
            .params
            .push(AbiParam::new(pointer_type));
    }
    context
        .func
        .signature
        .returns
        .push(AbiParam::new(types::I32));
    let function_id = module.declare_function(
        &format!("dm_resume_proc_{}", procedure.id),
        Linkage::Local,
        &context.func.signature,
    )?;
    let mut builder_context = FunctionBuilderContext::new();
    let mut function = FunctionBuilder::new(&mut context.func, &mut builder_context);
    let prologue = function.create_block();
    function.append_block_params_for_function_params(prologue);
    let blocks: BTreeMap<_, _> = procedure
        .blocks
        .iter()
        .map(|block| (block.id, function.create_block()))
        .collect();
    let resumes: BTreeMap<_, _> = procedure
        .blocks
        .iter()
        .map(|block| (block.id, function.create_block()))
        .collect();
    let states: BTreeMap<_, _> = procedure
        .blocks
        .iter()
        .map(|block| (block.id, block.id.0))
        .collect();
    for block in &procedure.blocks {
        for _ in &block.parameters {
            function.append_block_param(blocks[&block.id], types::F64);
            function.append_block_param(blocks[&block.id], types::I8);
        }
    }
    function.switch_to_block(prologue);
    let params = function.block_params(prologue).to_vec();
    let (argument_base, state_ptr, slots_ptr, tags_ptr, fuel_ptr, result_ptr) = (
        params[0], params[1], params[2], params[3], params[4], params[5],
    );
    let value_slot_count = procedure
        .blocks
        .iter()
        .flat_map(|block| &block.parameters)
        .map(|parameter| parameter.value.0 as usize + 1)
        .max()
        .unwrap_or(0);
    let argument_tag_base = value_slot_count;
    let state = function
        .ins()
        .load(types::I32, MemFlags::trusted(), state_ptr, 0);
    let mut dispatch = prologue;
    for (index, block) in procedure.blocks.iter().enumerate() {
        if index != 0 {
            function.switch_to_block(dispatch);
        }
        let next = function.create_block();
        let matches = function
            .ins()
            .icmp_imm(IntCC::Equal, state, i64::from(states[&block.id]));
        function
            .ins()
            .brif(matches, resumes[&block.id], &[], next, &[]);
        dispatch = next;
    }
    function.switch_to_block(dispatch);
    let invalid = function.ins().iconst(types::I32, 2);
    function.ins().return_(&[invalid]);

    for block in &procedure.blocks {
        function.switch_to_block(resumes[&block.id]);
        let mut args = Vec::with_capacity(block.parameters.len() * 2);
        for parameter in &block.parameters {
            let Some(payload_offset) = parameter
                .value
                .0
                .checked_mul(8)
                .and_then(|value| i32::try_from(value).ok())
            else {
                return Ok(None);
            };
            let Ok(tag_offset) = i32::try_from(parameter.value.0) else {
                return Ok(None);
            };
            args.push(function.ins().load(
                types::F64,
                MemFlags::trusted(),
                slots_ptr,
                payload_offset,
            ));
            args.push(
                function
                    .ins()
                    .load(types::I8, MemFlags::trusted(), tags_ptr, tag_offset),
            );
        }
        function.ins().jump(blocks[&block.id], &args);
    }

    let mut values = BTreeMap::new();
    let mut tags = BTreeMap::new();
    for block in &procedure.blocks {
        let native = blocks[&block.id];
        function.switch_to_block(native);
        for (parameter, pair) in block
            .parameters
            .iter()
            .zip(function.block_params(native).chunks_exact(2))
        {
            values.insert(parameter.value, pair[0]);
            tags.insert(parameter.value, pair[1]);
        }
        for instruction in &block.instructions {
            let Some(result) = instruction.result else {
                return Ok(None);
            };
            let (value, tag) = match &instruction.operation {
                Operation::Constant {
                    value: ConstantValue::Number(value),
                } => (
                    function.ins().f64const(f64::from(*value)),
                    function.ins().iconst(types::I8, i64::from(TAG_NUMBER)),
                ),
                Operation::Constant {
                    value: ConstantValue::Null,
                } => (
                    function.ins().f64const(0.0),
                    function.ins().iconst(types::I8, i64::from(TAG_NULL)),
                ),
                Operation::Constant { value } => {
                    let (payload, tag) = native_parts(match value {
                        ConstantValue::String(id) => NativeValue::String(*id),
                        ConstantValue::Type(id) => NativeValue::Type(*id),
                        ConstantValue::Resource(id) => NativeValue::Resource(*id),
                        ConstantValue::Procedure(id) => NativeValue::Procedure(*id),
                        _ => unreachable!(),
                    });
                    (
                        function.ins().f64const(payload),
                        function.ins().iconst(types::I8, i64::from(tag)),
                    )
                }
                Operation::Load {
                    place: Place::Argument(index),
                } if u16::from(*index) < procedure.argument_count => {
                    let payload = function.ins().load(
                        types::F64,
                        MemFlags::trusted(),
                        argument_base,
                        i32::from(*index) * 8,
                    );
                    let tag = function.ins().load(
                        types::I8,
                        MemFlags::trusted(),
                        tags_ptr,
                        i32::try_from(argument_tag_base + usize::from(*index)).map_err(|_| {
                            JitError::Ineligible {
                                procedure: procedure.id,
                                reason: "native argument tag offset exceeds addressing".into(),
                            }
                        })?,
                    );
                    (payload, tag)
                }
                Operation::Binary {
                    operation,
                    lhs,
                    rhs,
                } => {
                    if !matches!(
                        inferred.get(lhs),
                        Some(ReturnKind::Number | ReturnKind::Null)
                    ) || !matches!(
                        inferred.get(rhs),
                        Some(ReturnKind::Number | ReturnKind::Null)
                    ) {
                        return Ok(None);
                    }
                    let (Some(lhs), Some(rhs)) =
                        (values.get(lhs).copied(), values.get(rhs).copied())
                    else {
                        return Ok(None);
                    };
                    let value = match operation {
                        BinaryOperation::Add => function.ins().fadd(lhs, rhs),
                        BinaryOperation::Subtract => function.ins().fsub(lhs, rhs),
                        BinaryOperation::Multiply => function.ins().fmul(lhs, rhs),
                        BinaryOperation::Equal
                        | BinaryOperation::NotEqual
                        | BinaryOperation::Less
                        | BinaryOperation::LessEqual
                        | BinaryOperation::Greater
                        | BinaryOperation::GreaterEqual => {
                            lower_numeric_comparison(&mut function, *operation, lhs, rhs)
                        }
                        _ => return Ok(None),
                    };
                    (
                        value,
                        function.ins().iconst(types::I8, i64::from(TAG_NUMBER)),
                    )
                }
                Operation::Unary { operation, value } => {
                    if *operation == UnaryOperation::IsNull {
                        let Some(tag) = tags.get(value).copied() else {
                            return Ok(None);
                        };
                        let is_null =
                            function
                                .ins()
                                .icmp_imm(IntCC::Equal, tag, i64::from(TAG_NULL));
                        (
                            function.ins().fcvt_from_uint(types::F64, is_null),
                            function.ins().iconst(types::I8, i64::from(TAG_NUMBER)),
                        )
                    } else {
                        if !matches!(
                            inferred.get(value),
                            Some(ReturnKind::Number | ReturnKind::Null)
                        ) {
                            return Ok(None);
                        }
                        let Some(value) = values.get(value).copied() else {
                            return Ok(None);
                        };
                        if !numeric_unary_supported(*operation) {
                            return Ok(None);
                        }
                        (
                            lower_numeric_unary(&mut function, *operation, value),
                            function.ins().iconst(types::I8, i64::from(TAG_NUMBER)),
                        )
                    }
                }
                _ => return Ok(None),
            };
            values.insert(result, value);
            tags.insert(result, tag);
        }
        match &block.terminator {
            Terminator::Jump { target, arguments } => {
                let mut args = Vec::with_capacity(arguments.len() * 2);
                for value in arguments {
                    let (Some(payload), Some(tag)) =
                        (values.get(value).copied(), tags.get(value).copied())
                    else {
                        return Ok(None);
                    };
                    args.extend([payload, tag]);
                }
                emit_fueled_transfer(
                    &mut function,
                    blocks[target],
                    resumes[target],
                    states[target],
                    &procedure
                        .blocks
                        .iter()
                        .find(|block| block.id == *target)
                        .unwrap()
                        .parameters,
                    &args,
                    state_ptr,
                    slots_ptr,
                    tags_ptr,
                    fuel_ptr,
                    pointer_type,
                )?;
            }
            Terminator::Branch {
                condition,
                when_true,
                true_arguments,
                when_false,
                false_arguments,
            } => {
                let Some(condition_tag) = tags.get(condition).copied() else {
                    return Ok(None);
                };
                let Some(condition) = values.get(condition).copied() else {
                    return Ok(None);
                };
                let mut true_args = Vec::with_capacity(true_arguments.len() * 2);
                for value in true_arguments {
                    let (Some(payload), Some(tag)) =
                        (values.get(value).copied(), tags.get(value).copied())
                    else {
                        return Ok(None);
                    };
                    true_args.extend([payload, tag]);
                }
                let mut false_args = Vec::with_capacity(false_arguments.len() * 2);
                for value in false_arguments {
                    let (Some(payload), Some(tag)) =
                        (values.get(value).copied(), tags.get(value).copied())
                    else {
                        return Ok(None);
                    };
                    false_args.extend([payload, tag]);
                }
                let true_transfer = function.create_block();
                let false_transfer = function.create_block();
                let zero = function.ins().f64const(0.0);
                let payload_nonzero = function.ins().fcmp(FloatCC::NotEqual, condition, zero);
                let is_null =
                    function
                        .ins()
                        .icmp_imm(IntCC::Equal, condition_tag, i64::from(TAG_NULL));
                let is_number =
                    function
                        .ins()
                        .icmp_imm(IntCC::Equal, condition_tag, i64::from(TAG_NUMBER));
                let is_empty_string = function.ins().icmp_imm(
                    IntCC::Equal,
                    condition_tag,
                    i64::from(TAG_EMPTY_STRING),
                );
                let payload_zero = function.ins().bxor_imm(payload_nonzero, 1);
                let zero_number = function.ins().band(is_number, payload_zero);
                let falsey_tag = function.ins().bor(is_null, is_empty_string);
                let falsey = function.ins().bor(falsey_tag, zero_number);
                let condition = function.ins().bxor_imm(falsey, 1);
                function
                    .ins()
                    .brif(condition, true_transfer, &[], false_transfer, &[]);
                function.switch_to_block(true_transfer);
                emit_fueled_transfer(
                    &mut function,
                    blocks[when_true],
                    resumes[when_true],
                    states[when_true],
                    &procedure
                        .blocks
                        .iter()
                        .find(|block| block.id == *when_true)
                        .unwrap()
                        .parameters,
                    &true_args,
                    state_ptr,
                    slots_ptr,
                    tags_ptr,
                    fuel_ptr,
                    pointer_type,
                )?;
                function.switch_to_block(false_transfer);
                emit_fueled_transfer(
                    &mut function,
                    blocks[when_false],
                    resumes[when_false],
                    states[when_false],
                    &procedure
                        .blocks
                        .iter()
                        .find(|block| block.id == *when_false)
                        .unwrap()
                        .parameters,
                    &false_args,
                    state_ptr,
                    slots_ptr,
                    tags_ptr,
                    fuel_ptr,
                    pointer_type,
                )?;
            }
            Terminator::Return { value } => {
                let Some(value) = values.get(value).copied() else {
                    return Ok(None);
                };
                if inferred.get(value_id(&block.terminator)) != Some(&ReturnKind::Number) {
                    return Ok(None);
                }
                function
                    .ins()
                    .store(MemFlags::trusted(), value, result_ptr, 0);
                let complete = function.ins().iconst(types::I32, 0);
                function.ins().return_(&[complete]);
            }
            _ => return Ok(None),
        }
    }
    function.seal_all_blocks();
    function.finalize();
    module.define_function(function_id, &mut context)?;
    module.clear_context(&mut context);
    let slot_count = procedure
        .blocks
        .iter()
        .flat_map(|block| &block.parameters)
        .map(|parameter| parameter.value.0 as usize + 1)
        .max()
        .unwrap_or(0);
    Ok(Some(PendingResumableCode {
        function_id,
        arity: procedure.argument_count,
        slot_count: slot_count + usize::from(procedure.argument_count),
        entry_state: states[&procedure.entry],
        return_kind: ReturnKind::Number,
        deopt_instruction: None,
        host_request_instruction: None,
        guard_deopt_instruction: None,
        guard_valid_spills: Vec::new(),
        fuel_cost: 0,
        valid_spills_by_state: procedure
            .blocks
            .iter()
            .map(|block| {
                (
                    states[&block.id],
                    block
                        .parameters
                        .iter()
                        .map(|parameter| parameter.value.0 as usize)
                        .collect(),
                )
            })
            .collect(),
        required_spills: Vec::new(),
        required_tag_spills: Vec::new(),
        required_arguments: Vec::new(),
        argument_tag_base: Some(slot_count),
        local_slot_base: None,
        local_count: 0,
        written_locals: Vec::new(),
    }))
}

fn value_id(terminator: &Terminator) -> &rustydream_ir::mir::ValueId {
    match terminator {
        Terminator::Return { value } => value,
        _ => unreachable!(),
    }
}

fn ordinary_effectful_signature(module: &JITModule) -> Signature {
    let pointer = module.target_config().pointer_type();
    let mut signature = module.make_signature();
    signature
        .params
        .extend(std::iter::repeat_n(AbiParam::new(pointer), 7));
    signature.params.extend([
        AbiParam::new(types::I8),
        AbiParam::new(types::I32),
        AbiParam::new(pointer),
        AbiParam::new(pointer),
    ]);
    signature.returns.push(AbiParam::new(types::I8));
    signature
}

fn compile_ordinary_effectful(
    module: &mut JITModule,
    procedure: &Procedure,
    function_id: FuncId,
    callees: &BTreeMap<u32, FuncId>,
) -> Result<
    Option<(
        FuncId,
        usize,
        usize,
        usize,
        usize,
        usize,
        BTreeMap<(u32, Option<usize>), u32>,
    )>,
    JitError,
> {
    let Some(_) = procedure.blocks.first() else {
        return Ok(None);
    };
    let pointer_type = module.target_config().pointer_type();
    let mut context = module.make_context();
    context.func.signature = ordinary_effectful_signature(module);
    let mut builder_context = FunctionBuilderContext::new();
    let mut function = FunctionBuilder::new(&mut context.func, &mut builder_context);
    let entry = function.create_block();
    function.append_block_params_for_function_params(entry);
    function.switch_to_block(entry);
    let parameters = function.block_params(entry).to_vec();
    let runtime_context = parameters[0];
    let helpers = parameters[1];
    let argument_payloads = parameters[2];
    let argument_tags = parameters[3];
    let result_payload = parameters[4];
    let result_tag = parameters[5];
    let fuel_pointer = parameters[6];
    let charge_entry = parameters[7];
    let resume_state = parameters[8];
    let resume_payloads = parameters[9];
    let resume_tags = parameters[10];
    let value_slot_count = procedure
        .blocks
        .iter()
        .flat_map(|block| {
            block
                .parameters
                .iter()
                .map(|parameter| parameter.value)
                .chain(
                    block
                        .instructions
                        .iter()
                        .filter_map(|instruction| instruction.result),
                )
                .chain(block.terminator.values())
        })
        .map(|value| value.0 as usize + 1)
        .max()
        .unwrap_or(1);
    let temporary_slot_count = procedure
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .filter_map(|instruction| match &instruction.operation {
            Operation::CreateList { values } | Operation::FormatString { values, .. } => {
                Some(values.len())
            }
            Operation::Call {
                arguments: CallArguments::Positional(values),
                ..
            } => Some(values.len()),
            _ => None,
        })
        .max()
        .unwrap_or(0);
    let local_slot_base = value_slot_count.saturating_add(temporary_slot_count);
    let local_count = usize::from(procedure.local_count);
    let argument_slot_base = local_slot_base.saturating_add(local_count);
    let argument_count = usize::from(procedure.argument_count);
    let slot_count = argument_slot_base.saturating_add(argument_count);
    let slots = function.create_sized_stack_slot(StackSlotData::new(
        StackSlotKind::ExplicitSlot,
        u32::try_from(slot_count.saturating_mul(8)).unwrap_or(u32::MAX),
        3,
    ));
    let tags = function.create_sized_stack_slot(StackSlotData::new(
        StackSlotKind::ExplicitSlot,
        u32::try_from(slot_count).unwrap_or(u32::MAX),
        0,
    ));
    let state_slot =
        function.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, 4, 2));
    let dirty_slot = function.create_sized_stack_slot(StackSlotData::new(
        StackSlotKind::ExplicitSlot,
        u32::try_from(slot_count).unwrap_or(u32::MAX),
        0,
    ));
    let slots_pointer = function.ins().stack_addr(pointer_type, slots, 0);
    let tags_pointer = function.ins().stack_addr(pointer_type, tags, 0);
    let state_pointer = function.ins().stack_addr(pointer_type, state_slot, 0);
    let dirty_pointer = function.ins().stack_addr(pointer_type, dirty_slot, 0);
    let zero_i32 = function.ins().iconst(types::I32, 0);
    function
        .ins()
        .store(MemFlags::trusted(), zero_i32, state_pointer, 0);

    let mut helper_signature = Signature::new(function.func.signature.call_conv);
    helper_signature.params.extend([
        AbiParam::new(pointer_type),
        AbiParam::new(types::I32),
        AbiParam::new(types::I32),
        AbiParam::new(types::I32),
        AbiParam::new(pointer_type),
        AbiParam::new(pointer_type),
        AbiParam::new(pointer_type),
        AbiParam::new(pointer_type),
        AbiParam::new(pointer_type),
    ]);
    helper_signature.returns.push(AbiParam::new(types::I8));
    let helper_signature = function.import_signature(helper_signature);
    let failed = function.create_block();
    function.append_block_param(failed, types::I8);
    let fueled_entry = function.create_block();
    let available_fuel = function
        .ins()
        .load(pointer_type, MemFlags::trusted(), fuel_pointer, 0);
    let has_fuel = function.ins().icmp_imm(IntCC::NotEqual, available_fuel, 0);
    let nested = function.ins().icmp_imm(IntCC::Equal, charge_entry, 0);
    let can_enter = function.ins().bor(has_fuel, nested);
    let exhausted = function.ins().iconst(types::I8, 2);
    function
        .ins()
        .brif(can_enter, fueled_entry, &[], failed, &[exhausted]);
    function.switch_to_block(fueled_entry);
    let decremented_fuel = function.ins().iadd_imm(available_fuel, -1);
    let remaining_fuel = function
        .ins()
        .select(nested, available_fuel, decremented_fuel);
    function
        .ins()
        .store(MemFlags::trusted(), remaining_fuel, fuel_pointer, 0);
    macro_rules! invoke_helper {
        ($helper_index:expr, $first:expr, $second:expr, $third:expr) => {{
            let helper = function.ins().load(
                pointer_type,
                MemFlags::trusted(),
                helpers,
                i32::try_from($helper_index * std::mem::size_of::<NativeRuntimeHelper>())
                    .unwrap_or(i32::MAX),
            );
            let first = function.ins().iconst(types::I32, i64::from($first));
            let second = function.ins().iconst(types::I32, i64::from($second));
            let third = function.ins().iconst(types::I32, i64::from($third));
            let call = function.ins().call_indirect(
                helper_signature,
                helper,
                &[
                    runtime_context,
                    first,
                    second,
                    third,
                    slots_pointer,
                    tags_pointer,
                    fuel_pointer,
                    state_pointer,
                    dirty_pointer,
                ],
            );
            let status = function.inst_results(call)[0];
            let ok = function.ins().icmp_imm(IntCC::Equal, status, 0);
            let next = function.create_block();
            function.ins().brif(ok, next, &[], failed, &[status]);
            function.switch_to_block(next);
        }};
    }

    let native_blocks = procedure
        .blocks
        .iter()
        .map(|block| (block.id, function.create_block()))
        .collect::<BTreeMap<_, _>>();
    let block_order = procedure
        .blocks
        .iter()
        .enumerate()
        .map(|(index, block)| (block.id, index))
        .collect::<BTreeMap<_, _>>();
    let mut resume_states = BTreeMap::new();
    let mut next_resume_state = 1u32;
    for block in &procedure.blocks {
        for (instruction, operation) in block.instructions.iter().enumerate() {
            if matches!(operation.operation, Operation::Call { .. }) {
                resume_states.insert((block.id.0, Some(instruction)), next_resume_state);
                next_resume_state = next_resume_state.saturating_add(1);
                resume_states.insert(
                    (block.id.0, Some(instruction | ORDINARY_AFTER_CALL_BIT)),
                    next_resume_state,
                );
                next_resume_state = next_resume_state.saturating_add(1);
            }
        }
        let has_backedge = match &block.terminator {
            Terminator::Jump { target, .. } => block_order[target] <= block_order[&block.id],
            Terminator::Branch {
                when_true,
                when_false,
                ..
            } => {
                block_order[when_true] <= block_order[&block.id]
                    || block_order[when_false] <= block_order[&block.id]
            }
            _ => false,
        };
        if has_backedge {
            resume_states.insert((block.id.0, None), next_resume_state);
            next_resume_state = next_resume_state.saturating_add(1);
        }
    }
    let resume_blocks = resume_states
        .keys()
        .copied()
        .map(|position| (position, function.create_block()))
        .collect::<BTreeMap<_, _>>();
    let resume_load = function.create_block();
    let initial_entry = function.create_block();
    let is_initial = function.ins().icmp_imm(IntCC::Equal, resume_state, 0);
    function
        .ins()
        .brif(is_initial, initial_entry, &[], resume_load, &[]);
    function.switch_to_block(initial_entry);
    for local in 0..local_count {
        let slot = local_slot_base + local;
        let payload = function.ins().f64const(0.0);
        let tag = function.ins().iconst(types::I8, i64::from(TAG_NULL));
        function
            .ins()
            .stack_store(payload, slots, (slot * 8) as i32);
        function.ins().stack_store(tag, tags, slot as i32);
    }
    for argument in 0..argument_count {
        let slot = argument_slot_base + argument;
        let payload = function.ins().load(
            types::F64,
            MemFlags::trusted(),
            argument_payloads,
            i32::try_from(argument.saturating_mul(8)).unwrap_or(i32::MAX),
        );
        let tag = function.ins().load(
            types::I8,
            MemFlags::trusted(),
            argument_tags,
            i32::try_from(argument).unwrap_or(i32::MAX),
        );
        function
            .ins()
            .stack_store(payload, slots, (slot * 8) as i32);
        function.ins().stack_store(tag, tags, slot as i32);
    }
    function.ins().jump(native_blocks[&procedure.entry], &[]);
    function.switch_to_block(resume_load);
    for slot in 0..slot_count {
        let payload = function.ins().load(
            types::F64,
            MemFlags::trusted(),
            resume_payloads,
            i32::try_from(slot.saturating_mul(8)).unwrap_or(i32::MAX),
        );
        let tag = function.ins().load(
            types::I8,
            MemFlags::trusted(),
            resume_tags,
            i32::try_from(slot).unwrap_or(i32::MAX),
        );
        function
            .ins()
            .stack_store(payload, slots, (slot * 8) as i32);
        function.ins().stack_store(tag, tags, slot as i32);
    }
    let mut dispatch = resume_load;
    for (position, state) in &resume_states {
        let next = function.create_block();
        let matches = function
            .ins()
            .icmp_imm(IntCC::Equal, resume_state, i64::from(*state));
        function
            .ins()
            .brif(matches, resume_blocks[position], &[], next, &[]);
        function.switch_to_block(next);
        dispatch = next;
    }
    let invalid_resume = function.ins().iconst(types::I8, 4);
    function.ins().return_(&[invalid_resume]);
    let _ = dispatch;

    for block in &procedure.blocks {
        function.switch_to_block(native_blocks[&block.id]);
        let safepoint = |function: &mut FunctionBuilder<'_>, instruction: Option<usize>| {
            let capture = function.create_block();
            let continue_block = function.create_block();
            let available = function
                .ins()
                .load(pointer_type, MemFlags::trusted(), fuel_pointer, 0);
            let has_fuel = function.ins().icmp_imm(IntCC::NotEqual, available, 0);
            function
                .ins()
                .brif(has_fuel, continue_block, &[], capture, &[]);
            function.switch_to_block(capture);
            let helper = function.ins().load(
                pointer_type,
                MemFlags::trusted(),
                helpers,
                i32::try_from(
                    NATIVE_HELPER_ORDINARY_CAPTURE_SAFEPOINT
                        * std::mem::size_of::<NativeRuntimeHelper>(),
                )
                .unwrap_or(i32::MAX),
            );
            let source = function.ins().iconst(types::I32, i64::from(block.id.0));
            // The ordinary capture ABI uses this field for the generated
            // procedure id. The host can recover the source block index from
            // the stable block id, and unlike the outer ECS frame this id is
            // correct for a suspended nested native callee.
            let source_index = function.ins().iconst(types::I32, i64::from(procedure.id));
            let instruction = function.ins().iconst(
                types::I32,
                instruction
                    .and_then(|instruction| i64::try_from(instruction).ok())
                    .unwrap_or(-1),
            );
            let call = function.ins().call_indirect(
                helper_signature,
                helper,
                &[
                    runtime_context,
                    source,
                    source_index,
                    instruction,
                    slots_pointer,
                    tags_pointer,
                    fuel_pointer,
                    state_pointer,
                    dirty_pointer,
                ],
            );
            let status = function.inst_results(call)[0];
            function.ins().return_(&[status]);
            function.switch_to_block(continue_block);
            let remaining = function.ins().iadd_imm(available, -1);
            function
                .ins()
                .store(MemFlags::trusted(), remaining, fuel_pointer, 0);
        };
        for (instruction_index, instruction) in block.instructions.iter().enumerate() {
            let result_slot = instruction.result.map(|value| value.0 as usize);
            match &instruction.operation {
                Operation::Constant { value } => {
                    let Some(result) = result_slot else {
                        return Ok(None);
                    };
                    let (payload, tag) = match value {
                        ConstantValue::Null => (0.0, TAG_NULL),
                        ConstantValue::Number(value) => (f64::from(*value), TAG_NUMBER),
                        ConstantValue::String(value) => (f64::from(*value), TAG_STRING),
                        ConstantValue::Type(value) => (f64::from(*value), TAG_TYPE),
                        ConstantValue::Resource(value) => (f64::from(*value), TAG_RESOURCE),
                        ConstantValue::Procedure(value) => (f64::from(*value), TAG_PROCEDURE),
                    };
                    let payload = function.ins().f64const(payload);
                    let tag = function.ins().iconst(types::I8, i64::from(tag));
                    function
                        .ins()
                        .stack_store(payload, slots, (result * 8) as i32);
                    function.ins().stack_store(tag, tags, result as i32);
                }
                Operation::Load {
                    place: Place::Argument(index),
                } => {
                    let Some(result) = result_slot else {
                        return Ok(None);
                    };
                    let argument = argument_slot_base + usize::from(*index);
                    let payload =
                        function
                            .ins()
                            .stack_load(types::F64, slots, (argument * 8) as i32);
                    let tag = function.ins().stack_load(types::I8, tags, argument as i32);
                    function
                        .ins()
                        .stack_store(payload, slots, (result * 8) as i32);
                    function.ins().stack_store(tag, tags, result as i32);
                }
                Operation::Load {
                    place: Place::Local(index),
                } => {
                    let Some(result) = result_slot else {
                        return Ok(None);
                    };
                    let local = local_slot_base + usize::from(*index);
                    let payload = function
                        .ins()
                        .stack_load(types::F64, slots, (local * 8) as i32);
                    let tag = function.ins().stack_load(types::I8, tags, local as i32);
                    function
                        .ins()
                        .stack_store(payload, slots, (result * 8) as i32);
                    function.ins().stack_store(tag, tags, result as i32);
                }
                Operation::Store {
                    place: Place::Local(index),
                    value,
                } => {
                    let local = local_slot_base + usize::from(*index);
                    let payload =
                        function
                            .ins()
                            .stack_load(types::F64, slots, (value.0 as usize * 8) as i32);
                    let tag = function.ins().stack_load(types::I8, tags, value.0 as i32);
                    function
                        .ins()
                        .stack_store(payload, slots, (local * 8) as i32);
                    function.ins().stack_store(tag, tags, local as i32);
                }
                Operation::Load {
                    place: Place::Field { object, name },
                } => {
                    let Some(result) = result_slot else {
                        return Ok(None);
                    };
                    invoke_helper!(
                        NATIVE_HELPER_DIRECT_LOAD_FIELD,
                        object.0,
                        u32::try_from(result).unwrap_or(u32::MAX),
                        *name
                    );
                }
                Operation::Store {
                    place: Place::Field { object, name },
                    value,
                } => {
                    invoke_helper!(NATIVE_HELPER_DIRECT_STORE_FIELD, object.0, value.0, *name);
                }
                Operation::Load {
                    place: Place::Index { collection, key },
                } => {
                    let Some(result) = result_slot else {
                        return Ok(None);
                    };
                    invoke_helper!(
                        NATIVE_HELPER_DIRECT_LOAD_INDEX,
                        collection.0,
                        key.0,
                        u32::try_from(result).unwrap_or(u32::MAX)
                    );
                }
                Operation::Store {
                    place: Place::Index { collection, key },
                    value,
                } => {
                    invoke_helper!(
                        NATIVE_HELPER_DIRECT_STORE_INDEX,
                        collection.0,
                        key.0,
                        value.0
                    );
                }
                Operation::CreateList { values } => {
                    let Some(result) = result_slot else {
                        return Ok(None);
                    };
                    for (offset, value) in values.iter().enumerate() {
                        let payload = function.ins().stack_load(
                            types::F64,
                            slots,
                            (value.0 as usize * 8) as i32,
                        );
                        let tag = function.ins().stack_load(types::I8, tags, value.0 as i32);
                        function.ins().stack_store(
                            payload,
                            slots,
                            ((value_slot_count + offset) * 8) as i32,
                        );
                        function
                            .ins()
                            .stack_store(tag, tags, (value_slot_count + offset) as i32);
                    }
                    invoke_helper!(
                        NATIVE_HELPER_ORDINARY_CREATE_LIST,
                        u32::try_from(value_slot_count).unwrap_or(u32::MAX),
                        u32::try_from(values.len()).unwrap_or(u32::MAX),
                        u32::try_from(result).unwrap_or(u32::MAX)
                    );
                }
                Operation::FormatString { template, values } => {
                    let Some(result) = result_slot else {
                        return Ok(None);
                    };
                    let Ok(count) = u32::try_from(values.len()) else {
                        return Ok(None);
                    };
                    let Ok(result) = u32::try_from(result) else {
                        return Ok(None);
                    };
                    if count > 0x0fff || result > 0x000f_ffff {
                        return Ok(None);
                    }
                    for (offset, value) in values.iter().enumerate() {
                        let payload = function.ins().stack_load(
                            types::F64,
                            slots,
                            (value.0 as usize * 8) as i32,
                        );
                        let tag = function.ins().stack_load(types::I8, tags, value.0 as i32);
                        function.ins().stack_store(
                            payload,
                            slots,
                            ((value_slot_count + offset) * 8) as i32,
                        );
                        function
                            .ins()
                            .stack_store(tag, tags, (value_slot_count + offset) as i32);
                    }
                    invoke_helper!(
                        NATIVE_HELPER_ORDINARY_FORMAT_STRING,
                        *template,
                        u32::try_from(value_slot_count).unwrap_or(u32::MAX),
                        (count << 20) | result
                    );
                }
                Operation::Unary {
                    operation: UnaryOperation::Length,
                    value,
                } => {
                    let Some(result) = result_slot else {
                        return Ok(None);
                    };
                    invoke_helper!(
                        NATIVE_HELPER_DIRECT_LENGTH,
                        value.0,
                        u32::try_from(result).unwrap_or(u32::MAX),
                        0
                    );
                }
                Operation::Binary {
                    operation,
                    lhs,
                    rhs,
                } => {
                    let Some(result) = result_slot else {
                        return Ok(None);
                    };
                    let descriptor = ((*operation as u32) << 24)
                        | u32::try_from(result)
                            .unwrap_or(0x00ff_ffff)
                            .min(0x00ff_ffff);
                    invoke_helper!(NATIVE_HELPER_ORDINARY_BINARY, lhs.0, rhs.0, descriptor);
                }
                Operation::Unary { operation, value } => {
                    let Some(result) = result_slot else {
                        return Ok(None);
                    };
                    invoke_helper!(
                        NATIVE_HELPER_ORDINARY_UNARY,
                        value.0,
                        u32::try_from(result).unwrap_or(u32::MAX),
                        *operation as u32
                    );
                }
                Operation::OpenDream {
                    opcode: 0x36,
                    inputs,
                    output_count: 1,
                    ..
                } if inputs.len() == 2 => {
                    let Some(result) = result_slot else {
                        return Ok(None);
                    };
                    invoke_helper!(
                        NATIVE_HELPER_DIRECT_LIST_CONTAINS,
                        inputs[0].0,
                        inputs[1].0,
                        u32::try_from(result).unwrap_or(u32::MAX)
                    );
                }
                Operation::TupleElement { tuple, index: 0 } => {
                    let Some(result) = result_slot else {
                        return Ok(None);
                    };
                    let payload =
                        function
                            .ins()
                            .stack_load(types::F64, slots, (tuple.0 as usize * 8) as i32);
                    let tag = function.ins().stack_load(types::I8, tags, tuple.0 as i32);
                    function
                        .ins()
                        .stack_store(payload, slots, (result * 8) as i32);
                    function.ins().stack_store(tag, tags, result as i32);
                }
                Operation::Call {
                    target: CallTarget::Global(callee),
                    arguments,
                } => {
                    let resume = resume_blocks[&(block.id.0, Some(instruction_index))];
                    function.ins().jump(resume, &[]);
                    function.switch_to_block(resume);
                    safepoint(&mut function, Some(instruction_index));
                    let Some(result) = result_slot else {
                        return Ok(None);
                    };
                    let arguments = match arguments {
                        CallArguments::None => &[][..],
                        CallArguments::Positional(values) => values.as_slice(),
                        _ => return Ok(None),
                    };
                    let Some(&callee) = callees.get(callee) else {
                        return Ok(None);
                    };
                    for (offset, value) in arguments.iter().enumerate() {
                        let payload = function.ins().stack_load(
                            types::F64,
                            slots,
                            (value.0 as usize * 8) as i32,
                        );
                        let tag = function.ins().stack_load(types::I8, tags, value.0 as i32);
                        function.ins().stack_store(
                            payload,
                            slots,
                            ((value_slot_count + offset) * 8) as i32,
                        );
                        function
                            .ins()
                            .stack_store(tag, tags, (value_slot_count + offset) as i32);
                    }
                    let callee = module.declare_func_in_func(callee, function.func);
                    let callee_payloads = function.ins().stack_addr(
                        pointer_type,
                        slots,
                        (value_slot_count * 8) as i32,
                    );
                    let callee_tags =
                        function
                            .ins()
                            .stack_addr(pointer_type, tags, value_slot_count as i32);
                    let callee_result =
                        function
                            .ins()
                            .stack_addr(pointer_type, slots, (result * 8) as i32);
                    let callee_result_tag =
                        function.ins().stack_addr(pointer_type, tags, result as i32);
                    let nested_entry = function.ins().iconst(types::I8, 0);
                    let initial_state = function.ins().iconst(types::I32, 0);
                    let no_resume_payloads = function.ins().iconst(pointer_type, 0);
                    let no_resume_tags = function.ins().iconst(pointer_type, 0);
                    let call = function.ins().call(
                        callee,
                        &[
                            runtime_context,
                            helpers,
                            callee_payloads,
                            callee_tags,
                            callee_result,
                            callee_result_tag,
                            fuel_pointer,
                            nested_entry,
                            initial_state,
                            no_resume_payloads,
                            no_resume_tags,
                        ],
                    );
                    let status = function.inst_results(call)[0];
                    let ok = function.ins().icmp_imm(IntCC::Equal, status, 0);
                    let classify_failure = function.create_block();
                    let after_call = resume_blocks[&(
                        block.id.0,
                        Some(instruction_index | ORDINARY_AFTER_CALL_BIT),
                    )];
                    function
                        .ins()
                        .brif(ok, after_call, &[], classify_failure, &[]);
                    function.switch_to_block(classify_failure);
                    let suspended = function.ins().icmp_imm(IntCC::Equal, status, 2);
                    let capture_caller = function.create_block();
                    function
                        .ins()
                        .brif(suspended, capture_caller, &[], failed, &[status]);
                    function.switch_to_block(capture_caller);
                    safepoint(
                        &mut function,
                        Some(instruction_index | ORDINARY_AFTER_CALL_BIT),
                    );
                    let suspended = function.ins().iconst(types::I8, 2);
                    function.ins().return_(&[suspended]);
                    function.switch_to_block(after_call);
                }
                Operation::Load {
                    place: Place::Global(global),
                }
                | Operation::Store {
                    place: Place::Global(global),
                    ..
                } => {
                    let (helper_index, second) = match &instruction.operation {
                        Operation::Load { .. } => (
                            NATIVE_HELPER_DIRECT_LOAD_GLOBAL,
                            result_slot.ok_or_else(|| JitError::Ineligible {
                                procedure: procedure.id,
                                reason: "ordinary global load omitted result".into(),
                            })?,
                        ),
                        Operation::Store { value, .. } => {
                            (NATIVE_HELPER_DIRECT_STORE_GLOBAL, value.0 as usize)
                        }
                        _ => unreachable!(),
                    };
                    invoke_helper!(
                        helper_index,
                        *global,
                        u32::try_from(second).unwrap_or(u32::MAX),
                        0
                    );
                }
                _ => return Ok(None),
            }
        }
        if let Some(&resume) = resume_blocks.get(&(block.id.0, None)) {
            function.ins().jump(resume, &[]);
            function.switch_to_block(resume);
        }
        let transfer = |function: &mut FunctionBuilder<'_>,
                        target: rustydream_ir::mir::BlockId,
                        arguments: &[rustydream_ir::mir::ValueId]| {
            let parameters = &procedure
                .blocks
                .iter()
                .find(|candidate| candidate.id == target)
                .expect("verified edge target")
                .parameters;
            let copied = arguments
                .iter()
                .map(|value| {
                    let payload =
                        function
                            .ins()
                            .stack_load(types::F64, slots, (value.0 as usize * 8) as i32);
                    let tag = function.ins().stack_load(types::I8, tags, value.0 as i32);
                    (payload, tag)
                })
                .collect::<Vec<_>>();
            for (parameter, (payload, tag)) in parameters.iter().zip(copied) {
                function
                    .ins()
                    .stack_store(payload, slots, (parameter.value.0 as usize * 8) as i32);
                function
                    .ins()
                    .stack_store(tag, tags, parameter.value.0 as i32);
            }
        };
        match &block.terminator {
            Terminator::Jump { target, arguments } => {
                if block_order[target] <= block_order[&block.id] {
                    safepoint(&mut function, None);
                }
                transfer(&mut function, *target, arguments);
                function.ins().jump(native_blocks[target], &[]);
            }
            Terminator::Branch {
                condition,
                when_true,
                true_arguments,
                when_false,
                false_arguments,
            } => {
                let payload =
                    function
                        .ins()
                        .stack_load(types::F64, slots, (condition.0 as usize * 8) as i32);
                let tag = function
                    .ins()
                    .stack_load(types::I8, tags, condition.0 as i32);
                let mut truth_signature = Signature::new(function.func.signature.call_conv);
                truth_signature
                    .params
                    .extend([AbiParam::new(types::F64), AbiParam::new(types::I8)]);
                truth_signature.returns.push(AbiParam::new(types::I8));
                let truth_signature = function.import_signature(truth_signature);
                let callee = function
                    .ins()
                    .iconst(pointer_type, dm_tagged_truthy as *const () as usize as i64);
                let call = function
                    .ins()
                    .call_indirect(truth_signature, callee, &[payload, tag]);
                let truth = function.inst_results(call)[0];
                let valid = function.ins().icmp_imm(IntCC::NotEqual, truth, 2);
                let branch = function.create_block();
                let invalid = function.ins().iconst(types::I8, 4);
                function.ins().brif(valid, branch, &[], failed, &[invalid]);
                function.switch_to_block(branch);
                // Each successor gets its own parallel-copy block so writes for
                // one edge cannot corrupt the source values of the other edge.
                let true_copy = function.create_block();
                let false_copy = function.create_block();
                let nonzero = function.ins().icmp_imm(IntCC::NotEqual, truth, 0);
                function
                    .ins()
                    .brif(nonzero, true_copy, &[], false_copy, &[]);
                function.switch_to_block(true_copy);
                if block_order[when_true] <= block_order[&block.id] {
                    safepoint(&mut function, None);
                }
                transfer(&mut function, *when_true, true_arguments);
                function.ins().jump(native_blocks[when_true], &[]);
                function.switch_to_block(false_copy);
                if block_order[when_false] <= block_order[&block.id] {
                    safepoint(&mut function, None);
                }
                transfer(&mut function, *when_false, false_arguments);
                function.ins().jump(native_blocks[when_false], &[]);
            }
            Terminator::Return { value } => {
                let payload =
                    function
                        .ins()
                        .stack_load(types::F64, slots, (value.0 as usize * 8) as i32);
                let tag = function.ins().stack_load(types::I8, tags, value.0 as i32);
                function
                    .ins()
                    .store(MemFlags::trusted(), payload, result_payload, 0);
                function
                    .ins()
                    .store(MemFlags::trusted(), tag, result_tag, 0);
                let success = function.ins().iconst(types::I8, 0);
                function.ins().return_(&[success]);
            }
            _ => return Ok(None),
        }
    }
    function.switch_to_block(failed);
    let status = function.block_params(failed)[0];
    function.ins().return_(&[status]);
    function.seal_all_blocks();
    function.finalize();
    module.define_function(function_id, &mut context)?;
    module.clear_context(&mut context);
    Ok(Some((
        function_id,
        value_slot_count,
        slot_count,
        local_slot_base,
        local_count,
        argument_slot_base,
        resume_states,
    )))
}

#[allow(clippy::too_many_arguments)]
fn emit_fueled_transfer(
    function: &mut FunctionBuilder<'_>,
    target: cranelift_codegen::ir::Block,
    _resume: cranelift_codegen::ir::Block,
    target_state: u32,
    parameters: &[rustydream_ir::mir::BlockParameter],
    arguments: &[cranelift_codegen::ir::Value],
    state_ptr: cranelift_codegen::ir::Value,
    slots_ptr: cranelift_codegen::ir::Value,
    tags_ptr: cranelift_codegen::ir::Value,
    fuel_ptr: cranelift_codegen::ir::Value,
    pointer_type: cranelift_codegen::ir::Type,
) -> Result<(), JitError> {
    let yield_block = function.create_block();
    let continue_block = function.create_block();
    let fuel = function
        .ins()
        .load(pointer_type, MemFlags::trusted(), fuel_ptr, 0);
    let empty = function.ins().icmp_imm(IntCC::Equal, fuel, 0);
    function
        .ins()
        .brif(empty, yield_block, &[], continue_block, &[]);
    function.switch_to_block(yield_block);
    for (parameter, pair) in parameters.iter().zip(arguments.chunks_exact(2)) {
        let offset = i32::try_from(parameter.value.0.saturating_mul(8)).map_err(|_| {
            JitError::Ineligible {
                procedure: 0,
                reason: "native spill offset exceeds Cranelift addressing".into(),
            }
        })?;
        function
            .ins()
            .store(MemFlags::trusted(), pair[0], slots_ptr, offset);
        let tag_offset = i32::try_from(parameter.value.0).map_err(|_| JitError::Ineligible {
            procedure: 0,
            reason: "native tag spill offset exceeds Cranelift addressing".into(),
        })?;
        function
            .ins()
            .store(MemFlags::trusted(), pair[1], tags_ptr, tag_offset);
    }
    let state = function.ins().iconst(types::I32, i64::from(target_state));
    function
        .ins()
        .store(MemFlags::trusted(), state, state_ptr, 0);
    let yielded = function.ins().iconst(types::I32, 1);
    function.ins().return_(&[yielded]);
    function.switch_to_block(continue_block);
    let one = function.ins().iconst(pointer_type, 1);
    let remaining = function.ins().isub(fuel, one);
    function
        .ins()
        .store(MemFlags::trusted(), remaining, fuel_ptr, 0);
    function.ins().jump(target, arguments);
    Ok(())
}

fn compile_acyclic_cfg(
    module: &mut JITModule,
    procedure: &Procedure,
) -> Result<Option<(FuncId, ReturnKind)>, JitError> {
    if procedure
        .blocks
        .iter()
        .find(|block| block.id == procedure.entry)
        .is_none_or(|block| !block.parameters.is_empty())
    {
        return Ok(None);
    }
    let mut context = module.make_context();
    context
        .func
        .signature
        .params
        .push(AbiParam::new(module.target_config().pointer_type()));
    context
        .func
        .signature
        .returns
        .push(AbiParam::new(types::F64));
    let function_id = module.declare_function(
        &format!("dm_proc_{}", procedure.id),
        Linkage::Local,
        &context.func.signature,
    )?;
    let mut builder_context = FunctionBuilderContext::new();
    let mut function = FunctionBuilder::new(&mut context.func, &mut builder_context);
    let prologue = function.create_block();
    function.append_block_params_for_function_params(prologue);
    let native_blocks: BTreeMap<_, _> = procedure
        .blocks
        .iter()
        .map(|block| (block.id, function.create_block()))
        .collect();
    for block in &procedure.blocks {
        let native = native_blocks[&block.id];
        for _ in &block.parameters {
            function.append_block_param(native, types::F64);
        }
    }
    function.switch_to_block(prologue);
    function.ins().jump(native_blocks[&procedure.entry], &[]);
    function.seal_block(prologue);
    let argument_base = function.block_params(prologue)[0];
    let mut values = BTreeMap::new();
    let mut kinds = BTreeMap::new();
    let inferred_kinds = infer_value_kinds(procedure);
    let mut returns = Vec::new();

    for block in &procedure.blocks {
        let native = native_blocks[&block.id];
        function.switch_to_block(native);
        for (parameter, value) in block
            .parameters
            .iter()
            .zip(function.block_params(native).iter())
        {
            values.insert(parameter.value, *value);
            let Some(kind) = inferred_kinds.get(&parameter.value).copied() else {
                return Ok(None);
            };
            kinds.insert(parameter.value, kind);
        }
        for instruction in &block.instructions {
            let Some(result) = instruction.result else {
                return Ok(None);
            };
            let (value, kind) = match &instruction.operation {
                Operation::Constant { value } => {
                    let (payload, kind) = match value {
                        ConstantValue::Null => (0.0, ReturnKind::Null),
                        ConstantValue::Number(value) => (f64::from(*value), ReturnKind::Number),
                        ConstantValue::String(id) => (f64::from(*id), ReturnKind::String),
                        ConstantValue::Type(id) => (f64::from(*id), ReturnKind::Type),
                        ConstantValue::Resource(id) => (f64::from(*id), ReturnKind::Resource),
                        ConstantValue::Procedure(id) => (f64::from(*id), ReturnKind::Procedure),
                    };
                    (function.ins().f64const(payload), kind)
                }
                Operation::Load {
                    place: Place::Argument(index),
                } if u16::from(*index) < procedure.argument_count => (
                    function.ins().load(
                        types::F64,
                        MemFlags::trusted(),
                        argument_base,
                        i32::from(*index) * 8,
                    ),
                    ReturnKind::Number,
                ),
                Operation::Binary {
                    operation,
                    lhs,
                    rhs,
                } => {
                    let (lhs_kind, rhs_kind) = (kinds.get(lhs).copied(), kinds.get(rhs).copied());
                    let (Some(lhs), Some(rhs)) =
                        (values.get(lhs).copied(), values.get(rhs).copied())
                    else {
                        return Ok(None);
                    };
                    let value = match operation {
                        BinaryOperation::Add => function.ins().fadd(lhs, rhs),
                        BinaryOperation::Subtract => function.ins().fsub(lhs, rhs),
                        BinaryOperation::Multiply => function.ins().fmul(lhs, rhs),
                        BinaryOperation::Equal
                        | BinaryOperation::NotEqual
                        | BinaryOperation::Less
                        | BinaryOperation::LessEqual
                        | BinaryOperation::Greater
                        | BinaryOperation::GreaterEqual => {
                            let (Some(lhs_kind), Some(rhs_kind)) = (lhs_kind, rhs_kind) else {
                                return Ok(None);
                            };
                            if !comparable_kinds(lhs_kind, rhs_kind) {
                                return Ok(None);
                            }
                            if !matches!(
                                operation,
                                BinaryOperation::Equal | BinaryOperation::NotEqual
                            ) && !matches!(
                                (lhs_kind, rhs_kind),
                                (
                                    ReturnKind::Number | ReturnKind::Null,
                                    ReturnKind::Number | ReturnKind::Null
                                )
                            ) {
                                return Ok(None);
                            }
                            lower_numeric_comparison(&mut function, *operation, lhs, rhs)
                        }
                        _ => return Ok(None),
                    };
                    (value, ReturnKind::Number)
                }
                Operation::Unary { operation, value } => {
                    let value_id = *value;
                    if *operation == UnaryOperation::IsNull {
                        let Some(kind) = kinds.get(&value_id) else {
                            return Ok(None);
                        };
                        (
                            function
                                .ins()
                                .f64const(f64::from((*kind == ReturnKind::Null) as u8)),
                            ReturnKind::Number,
                        )
                    } else {
                        let Some(value) = values.get(value).copied() else {
                            return Ok(None);
                        };
                        if !numeric_unary_supported(*operation)
                            || !matches!(
                                kinds.get(&value_id),
                                Some(ReturnKind::Number | ReturnKind::Null)
                            )
                        {
                            return Ok(None);
                        }
                        let value = lower_numeric_unary(&mut function, *operation, value);
                        (value, ReturnKind::Number)
                    }
                }
                _ => return Ok(None),
            };
            values.insert(result, value);
            kinds.insert(result, kind);
        }
        match &block.terminator {
            Terminator::Jump { target, arguments } => {
                let args = arguments
                    .iter()
                    .map(|value| values.get(value).copied())
                    .collect::<Option<Vec<_>>>();
                let Some(args) = args else { return Ok(None) };
                function.ins().jump(native_blocks[target], &args);
            }
            Terminator::Branch {
                condition,
                when_true,
                true_arguments,
                when_false,
                false_arguments,
            } => {
                let Some(condition) = values.get(condition).copied() else {
                    return Ok(None);
                };
                let zero = function.ins().f64const(0.0);
                let condition = function.ins().fcmp(FloatCC::NotEqual, condition, zero);
                let true_args = true_arguments
                    .iter()
                    .map(|value| values.get(value).copied())
                    .collect::<Option<Vec<_>>>();
                let false_args = false_arguments
                    .iter()
                    .map(|value| values.get(value).copied())
                    .collect::<Option<Vec<_>>>();
                let (Some(true_args), Some(false_args)) = (true_args, false_args) else {
                    return Ok(None);
                };
                function.ins().brif(
                    condition,
                    native_blocks[when_true],
                    &true_args,
                    native_blocks[when_false],
                    &false_args,
                );
            }
            Terminator::Return { value } => {
                let (Some(value), Some(kind)) =
                    (values.get(value).copied(), kinds.get(value).copied())
                else {
                    return Ok(None);
                };
                returns.push(kind);
                function.ins().return_(&[value]);
            }
            _ => return Ok(None),
        }
    }
    let Some(return_kind) = returns.first().copied() else {
        return Ok(None);
    };
    if returns
        .iter()
        .any(|kind| std::mem::discriminant(kind) != std::mem::discriminant(&return_kind))
    {
        return Ok(None);
    }
    function.seal_all_blocks();
    function.finalize();
    module.define_function(function_id, &mut context)?;
    module.clear_context(&mut context);
    Ok(Some((function_id, return_kind)))
}

fn infer_value_kinds(procedure: &Procedure) -> BTreeMap<rustydream_ir::mir::ValueId, ReturnKind> {
    let mut kinds = BTreeMap::new();
    loop {
        let before = kinds.clone();
        for block in &procedure.blocks {
            for instruction in &block.instructions {
                let Some(result) = instruction.result else {
                    continue;
                };
                let kind = match &instruction.operation {
                    Operation::Constant { value } => Some(match value {
                        ConstantValue::Null => ReturnKind::Null,
                        ConstantValue::Number(_) => ReturnKind::Number,
                        ConstantValue::String(_) => ReturnKind::String,
                        ConstantValue::Type(_) => ReturnKind::Type,
                        ConstantValue::Resource(_) => ReturnKind::Resource,
                        ConstantValue::Procedure(_) => ReturnKind::Procedure,
                    }),
                    Operation::Binary { .. } | Operation::Unary { .. } => Some(ReturnKind::Number),
                    _ => instruction.result_type.as_ref().and_then(|ty| match ty {
                        rustydream_ir::mir::ValueType::Null => Some(ReturnKind::Null),
                        rustydream_ir::mir::ValueType::Number => Some(ReturnKind::Number),
                        rustydream_ir::mir::ValueType::String => Some(ReturnKind::String),
                        rustydream_ir::mir::ValueType::Resource => Some(ReturnKind::Resource),
                        rustydream_ir::mir::ValueType::Procedure => Some(ReturnKind::Procedure),
                        rustydream_ir::mir::ValueType::Type => Some(ReturnKind::Type),
                        rustydream_ir::mir::ValueType::Dynamic
                        | rustydream_ir::mir::ValueType::Object(_)
                        | rustydream_ir::mir::ValueType::Tuple(_) => None,
                    }),
                };
                if let Some(kind) = kind {
                    kinds.insert(result, kind);
                }
            }
            for (target, arguments) in terminator_edges(&block.terminator) {
                let Some(target) = procedure.blocks.iter().find(|block| block.id == target) else {
                    continue;
                };
                for (parameter, argument) in target.parameters.iter().zip(arguments) {
                    if let Some(kind) = kinds.get(argument).copied() {
                        match kinds.get(&parameter.value).copied() {
                            None => {
                                kinds.insert(parameter.value, kind);
                            }
                            Some(existing) if existing == kind => {}
                            Some(_) => {
                                kinds.remove(&parameter.value);
                            }
                        }
                    }
                }
            }
        }
        if kinds == before {
            break;
        }
    }
    kinds
}

fn terminator_edges(
    terminator: &Terminator,
) -> Vec<(rustydream_ir::mir::BlockId, &[rustydream_ir::mir::ValueId])> {
    match terminator {
        Terminator::Jump { target, arguments } => vec![(*target, arguments)],
        Terminator::Branch {
            when_true,
            true_arguments,
            when_false,
            false_arguments,
            ..
        } => {
            vec![(*when_true, true_arguments), (*when_false, false_arguments)]
        }
        _ => vec![],
    }
}

fn unsupported_kind(operation: &Operation, argument_count: u16) -> Option<&'static str> {
    match operation {
        Operation::Constant {
            value: ConstantValue::Number(_) | ConstantValue::Null,
        } => None,
        Operation::Constant { .. } => None,
        Operation::Load {
            place: Place::Argument(index),
        } if u16::from(*index) < argument_count => None,
        Operation::Load { .. } => Some("load"),
        Operation::Binary {
            operation:
                BinaryOperation::Add
                | BinaryOperation::Subtract
                | BinaryOperation::Multiply
                | BinaryOperation::Equal
                | BinaryOperation::NotEqual
                | BinaryOperation::Less
                | BinaryOperation::LessEqual
                | BinaryOperation::Greater
                | BinaryOperation::GreaterEqual,
            ..
        } => None,
        Operation::Binary { operation, .. } => Some(match operation {
            BinaryOperation::Divide => "binary divide",
            BinaryOperation::Modulus => "binary modulus",
            BinaryOperation::Add
            | BinaryOperation::Subtract
            | BinaryOperation::Multiply
            | BinaryOperation::Equal
            | BinaryOperation::NotEqual
            | BinaryOperation::Less
            | BinaryOperation::LessEqual
            | BinaryOperation::Greater
            | BinaryOperation::GreaterEqual => {
                unreachable!()
            }
        }),
        Operation::Unary { operation, .. }
            if *operation == UnaryOperation::IsNull || numeric_unary_supported(*operation) =>
        {
            None
        }
        Operation::Unary { operation, .. } => Some(match operation {
            UnaryOperation::BooleanNot => "unary boolean-not dynamic value",
            UnaryOperation::BitNot => unreachable!(),
            UnaryOperation::IsNull => unreachable!(),
            UnaryOperation::Length => "unary length",
            UnaryOperation::Sin
            | UnaryOperation::Cos
            | UnaryOperation::Tan
            | UnaryOperation::ArcSin
            | UnaryOperation::ArcCos
            | UnaryOperation::ArcTan
            | UnaryOperation::NaturalLog
            | UnaryOperation::Negate
            | UnaryOperation::Abs
            | UnaryOperation::Sqrt => unreachable!(),
        }),
        Operation::Discard { .. } => None,
        Operation::Store {
            place: Place::Local(_) | Place::Argument(_),
            ..
        } => None,
        Operation::Store { .. } => Some("store"),
        Operation::CreateList { .. } => Some("list allocation"),
        Operation::FormatString { .. } => Some("format string"),
        Operation::Call { .. } => Some("call"),
        Operation::OpenDream { .. } => Some("opaque OpenDream operation"),
        Operation::TupleElement { .. } => Some("tuple element"),
        Operation::PeekReference { .. } => Some("peek reference"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tagged_equality_defers_runtime_string_handles_to_canonical_semantics() {
        assert_eq!(
            unsafe { dm_tagged_equal(41.0, TAG_STRING, 41.0, TAG_STRING) },
            2
        );
        assert_eq!(
            unsafe { dm_tagged_equal(41.0, TAG_STRING, 7.0, TAG_EMPTY_STRING) },
            2
        );
        assert_eq!(
            unsafe { dm_tagged_equal(7.0, TAG_EMPTY_STRING, 9.0, TAG_EMPTY_STRING) },
            1
        );
    }
    use rustydream_ir::mir::*;

    fn instruction(result: u32, operation: Operation) -> Instruction {
        Instruction {
            result: Some(ValueId(result)),
            result_type: Some(ValueType::Number),
            operation,
            span: BytecodeSpan { start: 0, end: 1 },
        }
    }

    fn store(place: Place, value: u32) -> Instruction {
        Instruction {
            result: None,
            result_type: None,
            operation: Operation::Store {
                place,
                value: ValueId(value),
            },
            span: BytecodeSpan { start: 0, end: 1 },
        }
    }

    #[test]
    fn production_full_only_promotes_the_ordinary_atomic_tier_lazily() {
        let procedure = Procedure {
            id: 3,
            name: "production_atomic".into(),
            argument_count: 0,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                exception: None,
                instructions: vec![instruction(
                    0,
                    Operation::Constant {
                        value: ConstantValue::Number(42.0),
                    },
                )],
                terminator: Terminator::Return { value: ValueId(0) },
            }],
        };
        let mut compiled = CompiledModule::compile_optimized_full_only(&MirModule {
            procedures: vec![procedure.clone()],
            ..Default::default()
        })
        .unwrap();
        assert!(!compiled.full_atomic_call_available(3));
        assert!(compiled.promote_atomic_procedure(&procedure).unwrap());
        assert!(compiled.full_atomic_call_available(3));
        let mut fuel = 1;
        assert_eq!(
            compiled.poll_values(3, &[], &mut fuel),
            NativePoll::Complete(NativeValue::Number(42.0))
        );
        assert_eq!(fuel, 0);
    }

    #[test]
    fn frame_private_stores_preserve_value_kinds() {
        let procedure = Procedure {
            id: 4,
            name: "private_stores".into(),
            argument_count: 1,
            parameters: vec![],
            local_count: 1,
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
                            value: ConstantValue::String(27),
                        },
                    ),
                    store(Place::Local(0), 0),
                    instruction(
                        1,
                        Operation::Load {
                            place: Place::Local(0),
                        },
                    ),
                    store(Place::Argument(0), 1),
                    instruction(
                        2,
                        Operation::Load {
                            place: Place::Argument(0),
                        },
                    ),
                ],
                terminator: Terminator::Return { value: ValueId(2) },
            }],
        };
        let compiled = CompiledModule::compile_optimized(&MirModule {
            procedures: vec![procedure],
            ..Default::default()
        })
        .unwrap();
        assert_eq!(
            compiled.invoke_numbers(4, &[99.0]),
            Some(NativeValue::String(27))
        );
    }

    #[test]
    fn full_dispatcher_keeps_list_locals_in_the_native_frame() {
        let mut load_argument = instruction(
            0,
            Operation::Load {
                place: Place::Argument(0),
            },
        );
        load_argument.result_type = Some(ValueType::Dynamic);
        let mut load_local = instruction(
            1,
            Operation::Load {
                place: Place::Local(0),
            },
        );
        load_local.result_type = Some(ValueType::Dynamic);
        let procedure = Procedure {
            id: 5,
            name: "native_list_local".into(),
            argument_count: 1,
            parameters: vec![],
            local_count: 1,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                exception: None,
                instructions: vec![load_argument, store(Place::Local(0), 0), load_local],
                terminator: Terminator::Return { value: ValueId(1) },
            }],
        };
        let compiled = CompiledModule::compile(&MirModule {
            procedures: vec![procedure],
            ..Default::default()
        })
        .unwrap();
        let mut fuel = 3;
        assert_eq!(
            compiled.poll_full_values(5, &[NativeValue::List(0x1234)], None, &mut fuel),
            NativePoll::Complete(NativeValue::List(0x1234))
        );
        assert_eq!(fuel, 2);
    }

    #[test]
    fn compiles_pure_numeric_leaf_and_rejects_world_effects() {
        let pure = Procedure {
            id: 0,
            name: "pure".into(),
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
                ],
                terminator: Terminator::Return { value: ValueId(2) },
            }],
        };
        let effectful = Procedure {
            id: 1,
            name: "effectful".into(),
            argument_count: 0,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                exception: None,
                instructions: vec![instruction(
                    0,
                    Operation::Load {
                        place: Place::Global(0),
                    },
                )],
                terminator: Terminator::Return { value: ValueId(0) },
            }],
        };
        let null_leaf = Procedure {
            id: 2,
            name: "null_leaf".into(),
            argument_count: 0,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                exception: None,
                instructions: vec![instruction(
                    0,
                    Operation::Constant {
                        value: ConstantValue::Null,
                    },
                )],
                terminator: Terminator::Return { value: ValueId(0) },
            }],
        };
        let string_leaf = Procedure {
            id: 3,
            name: "string_leaf".into(),
            argument_count: 0,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                exception: None,
                instructions: vec![instruction(
                    0,
                    Operation::Constant {
                        value: ConstantValue::String(27),
                    },
                )],
                terminator: Terminator::Return { value: ValueId(0) },
            }],
        };
        let compiled = CompiledModule::compile(&MirModule {
            procedures: vec![pure, effectful, null_leaf, string_leaf],
            ..Default::default()
        })
        .unwrap();
        assert_eq!(compiled.compiled_count(), 3);
        assert_eq!(
            compiled.invoke_numbers(0, &[]),
            Some(NativeValue::Number(42.0))
        );
        assert!(!compiled.contains(1));
        assert_eq!(compiled.invoke_numbers(2, &[]), Some(NativeValue::Null));
        assert_eq!(
            compiled.invoke_numbers(3, &[]),
            Some(NativeValue::String(27))
        );
    }

    #[test]
    fn direct_global_native_calls_are_acyclic_tagged_and_charge_nested_fuel() {
        let leaf = Procedure {
            id: 500,
            name: "leaf".into(),
            argument_count: 0,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                exception: None,
                instructions: vec![instruction(
                    0,
                    Operation::Constant {
                        value: ConstantValue::Number(40.0),
                    },
                )],
                terminator: Terminator::Return { value: ValueId(0) },
            }],
        };
        let caller = Procedure {
            id: 501,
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
                instructions: vec![
                    instruction(
                        0,
                        Operation::Call {
                            target: CallTarget::Global(500),
                            arguments: CallArguments::None,
                        },
                    ),
                    instruction(
                        1,
                        Operation::Constant {
                            value: ConstantValue::Number(2.0),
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
            }],
        };
        let compiled = CompiledModule::compile_optimized(&MirModule {
            procedures: vec![caller, leaf],
            ..Default::default()
        })
        .unwrap();
        assert_eq!(
            compiled.invoke_numbers(501, &[]),
            Some(NativeValue::Number(42.0))
        );
        let mut fuel = 3;
        let short = compiled.poll_numbers(501, &[], &mut fuel);
        assert!(
            matches!(short, NativePoll::Yielded(_)),
            "{short:?}, fuel={fuel}"
        );
        let mut fuel = 4;
        assert_eq!(
            compiled.poll_numbers(501, &[], &mut fuel),
            NativePoll::Complete(NativeValue::Number(42.0))
        );
        assert_eq!(fuel, 0);
    }

    #[test]
    fn recursive_direct_call_graph_fails_closed() {
        let recursive = Procedure {
            id: 510,
            name: "recursive".into(),
            argument_count: 0,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                exception: None,
                instructions: vec![instruction(
                    0,
                    Operation::Call {
                        target: CallTarget::Global(510),
                        arguments: CallArguments::None,
                    },
                )],
                terminator: Terminator::Return { value: ValueId(0) },
            }],
        };
        let compiled = CompiledModule::compile_optimized(&MirModule {
            procedures: vec![recursive],
            ..Default::default()
        })
        .unwrap();
        assert!(!compiled.contains(510));
    }

    #[test]
    fn direct_calls_preserve_non_numeric_return_tags() {
        let string_leaf = Procedure {
            id: 520,
            name: "string_leaf".into(),
            argument_count: 0,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                exception: None,
                instructions: vec![instruction(
                    0,
                    Operation::Constant {
                        value: ConstantValue::String(77),
                    },
                )],
                terminator: Terminator::Return { value: ValueId(0) },
            }],
        };
        let caller = Procedure {
            id: 521,
            name: "tagged_caller".into(),
            argument_count: 0,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                exception: None,
                instructions: vec![instruction(
                    0,
                    Operation::Call {
                        target: CallTarget::Global(520),
                        arguments: CallArguments::None,
                    },
                )],
                terminator: Terminator::Return { value: ValueId(0) },
            }],
        };
        let compiled = CompiledModule::compile_optimized(&MirModule {
            procedures: vec![caller, string_leaf],
            ..Default::default()
        })
        .unwrap();
        assert_eq!(
            compiled.invoke_numbers(521, &[]),
            Some(NativeValue::String(77))
        );
    }

    #[test]
    fn direct_calls_transport_dynamic_null_distinct_from_numeric_zero() {
        let mut load = instruction(
            0,
            Operation::Load {
                place: Place::Argument(0),
            },
        );
        load.result_type = Some(ValueType::Dynamic);
        let predicate = Procedure {
            id: 530,
            name: "is_null".into(),
            argument_count: 1,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                exception: None,
                instructions: vec![
                    load.clone(),
                    instruction(
                        1,
                        Operation::Unary {
                            operation: UnaryOperation::IsNull,
                            value: ValueId(0),
                        },
                    ),
                ],
                terminator: Terminator::Return { value: ValueId(1) },
            }],
        };
        let caller = Procedure {
            id: 531,
            name: "forward_to_is_null".into(),
            argument_count: 1,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                exception: None,
                instructions: vec![
                    load,
                    instruction(
                        1,
                        Operation::Call {
                            target: CallTarget::Global(530),
                            arguments: CallArguments::Positional(vec![ValueId(0)]),
                        },
                    ),
                ],
                terminator: Terminator::Return { value: ValueId(1) },
            }],
        };
        let compiled = CompiledModule::compile_optimized(&MirModule {
            procedures: vec![caller, predicate],
            ..Default::default()
        })
        .unwrap();
        let mut fuel = 4;
        assert_eq!(
            compiled.poll_values(531, &[NativeValue::Null], &mut fuel),
            NativePoll::Complete(NativeValue::Number(1.0))
        );
        let mut fuel = 4;
        assert_eq!(
            compiled.poll_values(531, &[NativeValue::Number(0.0)], &mut fuel),
            NativePoll::Complete(NativeValue::Number(0.0))
        );
        let mut fuel = 4;
        assert_eq!(
            compiled.poll_values(531, &[NativeValue::Entity(u64::MAX)], &mut fuel),
            NativePoll::Complete(NativeValue::Number(0.0))
        );
    }

    #[test]
    fn direct_calls_accept_and_return_non_numeric_scalar_arguments() {
        let mut typed_load = instruction(
            0,
            Operation::Load {
                place: Place::Argument(0),
            },
        );
        typed_load.result_type = Some(ValueType::String);
        let identity = Procedure {
            id: 540,
            name: "string_identity".into(),
            argument_count: 1,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                exception: None,
                instructions: vec![typed_load.clone()],
                terminator: Terminator::Return { value: ValueId(0) },
            }],
        };
        let caller = Procedure {
            id: 541,
            name: "string_forwarder".into(),
            argument_count: 1,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                exception: None,
                instructions: vec![typed_load, {
                    let mut call = instruction(
                        1,
                        Operation::Call {
                            target: CallTarget::Global(540),
                            arguments: CallArguments::Positional(vec![ValueId(0)]),
                        },
                    );
                    call.result_type = Some(ValueType::String);
                    call
                }],
                terminator: Terminator::Return { value: ValueId(1) },
            }],
        };
        let compiled = CompiledModule::compile_optimized(&MirModule {
            procedures: vec![caller, identity],
            ..Default::default()
        })
        .unwrap();
        let mut fuel = 3;
        assert_eq!(
            compiled.poll_values(541, &[NativeValue::String(77)], &mut fuel),
            NativePoll::Complete(NativeValue::String(77))
        );
    }

    #[test]
    fn opaque_native_handles_round_trip_all_identity_bits() {
        // Exercise values above f64's integer precision limit and NaN-shaped
        // payloads: handles are transported as bits, never numeric casts.
        for value in [
            NativeValue::Entity(0xfedc_ba98_7654_3210),
            NativeValue::List(0x7ff8_0000_0000_0042),
            NativeValue::AssociativeList(0xffff_ffff_ffff_ffff),
        ] {
            let (payload, tag) = native_parts(value);
            assert_eq!(native_from_parts(payload, tag), Some(value));
        }
    }

    #[test]
    fn compiled_numeric_arguments_match_dm_precision_rules() {
        let procedure = Procedure {
            id: 7,
            name: "numeric_args".into(),
            argument_count: 2,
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
                        Operation::Load {
                            place: Place::Argument(0),
                        },
                    ),
                    instruction(
                        1,
                        Operation::Load {
                            place: Place::Argument(1),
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
            }],
        };
        let compiled = CompiledModule::compile(&MirModule {
            procedures: vec![procedure],
            ..Default::default()
        })
        .unwrap();
        assert_eq!(
            compiled.invoke_numbers(7, &[20.25, 21.75]),
            Some(NativeValue::Number(42.0))
        );
        assert_eq!(compiled.invoke_numbers(7, &[1.0]), None);
        let mut fuel = 0;
        let NativePoll::Yielded(continuation) =
            compiled.poll_numbers(7, &[20.25, 21.75], &mut fuel)
        else {
            panic!("zero fuel must preserve a native continuation");
        };
        fuel = 1;
        let NativePoll::Yielded(continuation) = compiled.resume(continuation, &mut fuel) else {
            panic!("a native leaf must not overrun its exact MIR fuel cost");
        };
        assert_eq!(fuel, 1);
        fuel = 3;
        assert_eq!(
            compiled.resume(continuation, &mut fuel),
            NativePoll::Complete(NativeValue::Number(42.0))
        );
        assert_eq!(fuel, 0);
    }

    #[test]
    fn compiles_acyclic_cfg_branches() {
        let procedure = Procedure {
            id: 9,
            name: "branch".into(),
            argument_count: 1,
            parameters: vec![ParameterMetadata {
                name: "condition".into(),
                default: None,
            }],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![
                BasicBlock {
                    id: BlockId(0),
                    bytecode_offset: 0,
                    parameters: vec![],
                    exception: None,
                    instructions: vec![instruction(
                        0,
                        Operation::Load {
                            place: Place::Argument(0),
                        },
                    )],
                    terminator: Terminator::Branch {
                        condition: ValueId(0),
                        when_true: BlockId(1),
                        true_arguments: vec![],
                        when_false: BlockId(2),
                        false_arguments: vec![],
                    },
                },
                BasicBlock {
                    id: BlockId(1),
                    bytecode_offset: 1,
                    parameters: vec![],
                    exception: None,
                    instructions: vec![instruction(
                        1,
                        Operation::Constant {
                            value: ConstantValue::Number(10.0),
                        },
                    )],
                    terminator: Terminator::Return { value: ValueId(1) },
                },
                BasicBlock {
                    id: BlockId(2),
                    bytecode_offset: 2,
                    parameters: vec![],
                    exception: None,
                    instructions: vec![instruction(
                        2,
                        Operation::Constant {
                            value: ConstantValue::Number(20.0),
                        },
                    )],
                    terminator: Terminator::Return { value: ValueId(2) },
                },
            ],
        };
        let compiled = CompiledModule::compile(&MirModule {
            procedures: vec![procedure],
            ..Default::default()
        })
        .unwrap();
        assert_eq!(
            compiled.invoke_numbers(9, &[1.0]),
            Some(NativeValue::Number(10.0))
        );
        assert_eq!(
            compiled.invoke_numbers(9, &[0.0]),
            Some(NativeValue::Number(20.0))
        );
    }

    #[test]
    fn infers_dynamic_join_parameter_from_verified_edges() {
        let blocks = vec![
            BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                exception: None,
                instructions: vec![instruction(
                    0,
                    Operation::Load {
                        place: Place::Argument(0),
                    },
                )],
                terminator: Terminator::Branch {
                    condition: ValueId(0),
                    when_true: BlockId(1),
                    true_arguments: vec![],
                    when_false: BlockId(2),
                    false_arguments: vec![],
                },
            },
            BasicBlock {
                id: BlockId(1),
                bytecode_offset: 1,
                parameters: vec![],
                exception: None,
                instructions: vec![instruction(
                    1,
                    Operation::Constant {
                        value: ConstantValue::Number(3.0),
                    },
                )],
                terminator: Terminator::Jump {
                    target: BlockId(3),
                    arguments: vec![ValueId(1)],
                },
            },
            BasicBlock {
                id: BlockId(2),
                bytecode_offset: 2,
                parameters: vec![],
                exception: None,
                instructions: vec![instruction(
                    2,
                    Operation::Constant {
                        value: ConstantValue::Number(4.0),
                    },
                )],
                terminator: Terminator::Jump {
                    target: BlockId(3),
                    arguments: vec![ValueId(2)],
                },
            },
            BasicBlock {
                id: BlockId(3),
                bytecode_offset: 3,
                parameters: vec![BlockParameter {
                    value: ValueId(3),
                    ty: ValueType::Dynamic,
                }],
                instructions: vec![],
                exception: None,
                terminator: Terminator::Return { value: ValueId(3) },
            },
        ];
        let procedure = Procedure {
            id: 12,
            name: "join".into(),
            argument_count: 1,
            parameters: vec![ParameterMetadata {
                name: "condition".into(),
                default: None,
            }],
            local_count: 0,
            entry: BlockId(0),
            blocks,
        };
        let compiled = CompiledModule::compile(&MirModule {
            procedures: vec![procedure],
            ..Default::default()
        })
        .unwrap();
        assert_eq!(
            compiled.invoke_numbers(12, &[1.0]),
            Some(NativeValue::Number(3.0))
        );
        assert_eq!(
            compiled.invoke_numbers(12, &[0.0]),
            Some(NativeValue::Number(4.0))
        );
    }

    #[test]
    fn cyclic_native_cfg_yields_and_resumes_with_spilled_parameters() {
        let number_parameter = |value| BlockParameter {
            value: ValueId(value),
            ty: ValueType::Number,
        };
        let procedure = Procedure {
            id: 20,
            name: "countdown".into(),
            argument_count: 1,
            parameters: vec![ParameterMetadata {
                name: "count".into(),
                default: None,
            }],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![
                BasicBlock {
                    id: BlockId(0),
                    bytecode_offset: 0,
                    parameters: vec![],
                    exception: None,
                    instructions: vec![instruction(
                        0,
                        Operation::Load {
                            place: Place::Argument(0),
                        },
                    )],
                    terminator: Terminator::Jump {
                        target: BlockId(1),
                        arguments: vec![ValueId(0)],
                    },
                },
                BasicBlock {
                    id: BlockId(1),
                    bytecode_offset: 1,
                    parameters: vec![number_parameter(1)],
                    instructions: vec![],
                    exception: None,
                    terminator: Terminator::Branch {
                        condition: ValueId(1),
                        when_true: BlockId(2),
                        true_arguments: vec![ValueId(1)],
                        when_false: BlockId(3),
                        false_arguments: vec![ValueId(1)],
                    },
                },
                BasicBlock {
                    id: BlockId(2),
                    bytecode_offset: 2,
                    parameters: vec![number_parameter(2)],
                    exception: None,
                    instructions: vec![
                        instruction(
                            3,
                            Operation::Constant {
                                value: ConstantValue::Number(1.0),
                            },
                        ),
                        instruction(
                            4,
                            Operation::Binary {
                                operation: BinaryOperation::Subtract,
                                lhs: ValueId(2),
                                rhs: ValueId(3),
                            },
                        ),
                    ],
                    terminator: Terminator::Jump {
                        target: BlockId(1),
                        arguments: vec![ValueId(4)],
                    },
                },
                BasicBlock {
                    id: BlockId(3),
                    bytecode_offset: 3,
                    parameters: vec![number_parameter(5)],
                    instructions: vec![],
                    exception: None,
                    terminator: Terminator::Return { value: ValueId(5) },
                },
            ],
        };
        let mut compiled = CompiledModule::compile_optimized_full_only(&MirModule {
            procedures: vec![procedure.clone()],
            ..Default::default()
        })
        .unwrap();
        compiled.promote_full_procedure(&procedure).unwrap();
        let mut fuel = 1;
        let NativePoll::Yielded(mut continuation) =
            compiled.poll_full_values(20, &[NativeValue::Number(3.0)], None, &mut fuel)
        else {
            panic!("countdown must yield with one edge of fuel");
        };
        for _ in 0..8 {
            fuel = 1;
            match compiled.poll_full_values(
                20,
                &[NativeValue::Number(3.0)],
                Some(continuation),
                &mut fuel,
            ) {
                NativePoll::Yielded(next) => continuation = next,
                NativePoll::Complete(value) => {
                    assert_eq!(value, NativeValue::Number(0.0));
                    return;
                }
                NativePoll::CompleteImplicitReturn => {
                    panic!("numeric loop returned an implicit DM register")
                }
                NativePoll::Deoptimized(_) => panic!("compiled loop deoptimized unexpectedly"),
                NativePoll::HostRequest(_) => panic!("compiled loop requested host unexpectedly"),
                NativePoll::NotCompiled => panic!("compiled loop deoptimized unexpectedly"),
            }
        }
        panic!("countdown did not complete after bounded resumptions");
    }

    #[test]
    fn cyclic_cfg_preserves_dynamic_scalar_tags_across_edges_and_yield() {
        let dynamic_load = Instruction {
            result: Some(ValueId(0)),
            result_type: Some(ValueType::Dynamic),
            operation: Operation::Load {
                place: Place::Argument(0),
            },
            span: BytecodeSpan { start: 0, end: 1 },
        };
        let procedure = Procedure {
            id: 21,
            name: "tagged_loop".into(),
            argument_count: 1,
            parameters: vec![ParameterMetadata {
                name: "value".into(),
                default: None,
            }],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![
                BasicBlock {
                    id: BlockId(0),
                    bytecode_offset: 0,
                    parameters: vec![],
                    exception: None,
                    instructions: vec![dynamic_load],
                    terminator: Terminator::Jump {
                        target: BlockId(1),
                        arguments: vec![ValueId(0)],
                    },
                },
                BasicBlock {
                    id: BlockId(1),
                    bytecode_offset: 1,
                    parameters: vec![BlockParameter {
                        value: ValueId(1),
                        ty: ValueType::Dynamic,
                    }],
                    exception: None,
                    instructions: vec![instruction(
                        2,
                        Operation::Unary {
                            operation: UnaryOperation::IsNull,
                            value: ValueId(1),
                        },
                    )],
                    terminator: Terminator::Branch {
                        condition: ValueId(2),
                        when_true: BlockId(2),
                        true_arguments: vec![ValueId(2)],
                        when_false: BlockId(1),
                        false_arguments: vec![ValueId(1)],
                    },
                },
                BasicBlock {
                    id: BlockId(2),
                    bytecode_offset: 2,
                    parameters: vec![BlockParameter {
                        value: ValueId(3),
                        ty: ValueType::Number,
                    }],
                    exception: None,
                    instructions: vec![],
                    terminator: Terminator::Return { value: ValueId(3) },
                },
            ],
        };
        let compiled = CompiledModule::compile(&MirModule {
            procedures: vec![procedure],
            ..Default::default()
        })
        .unwrap();

        let mut fuel = 2;
        assert_eq!(
            compiled.poll_values(21, &[NativeValue::Null], &mut fuel),
            NativePoll::Complete(NativeValue::Number(1.0))
        );

        let mut fuel = 1;
        let NativePoll::Yielded(continuation) =
            compiled.poll_values(21, &[NativeValue::String(77)], &mut fuel)
        else {
            panic!("non-null dynamic loop must yield");
        };
        assert!(
            continuation
                .spills
                .iter()
                .any(|value| *value == Some(NativeValue::String(77)))
        );
        assert_eq!(continuation.tagged_arguments, vec![NativeValue::String(77)]);
    }

    #[test]
    fn effectful_entry_region_deoptimizes_with_exact_ssa_spills() {
        let procedure = Procedure {
            id: 30,
            name: "region".into(),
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
                        Operation::Constant {
                            value: ConstantValue::Number(2.0),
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
                        7,
                        Operation::Unary {
                            operation: UnaryOperation::Negate,
                            value: ValueId(2),
                        },
                    ),
                    Instruction {
                        result: None,
                        result_type: None,
                        operation: Operation::Store {
                            place: Place::Global(0),
                            value: ValueId(7),
                        },
                        span: BytecodeSpan { start: 4, end: 5 },
                    },
                ],
                terminator: Terminator::Return { value: ValueId(7) },
            }],
        };
        let compiled = CompiledModule::compile(&MirModule {
            global_count: 1,
            procedures: vec![procedure],
            ..Default::default()
        })
        .unwrap();
        let mut fuel = 10;
        let NativePoll::Deoptimized(continuation) = compiled.poll_numbers(30, &[5.0], &mut fuel)
        else {
            panic!("effectful boundary must return an exact MIR continuation");
        };
        assert_eq!(continuation.block, Some(0));
        assert_eq!(continuation.instruction, 4);
        assert_eq!(continuation.spills[7], Some(NativeValue::Number(-10.0)));
        assert_eq!(
            &continuation.spills[3..7],
            &[None, None, None, None],
            "undefined SSA slots must remain absent across deoptimization"
        );
        assert_eq!(fuel, 6);
    }

    #[test]
    fn reentry_region_uses_runtime_tag_for_dynamic_is_null() {
        let procedure = Procedure {
            id: 31,
            name: "dynamic_is_null".into(),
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
                    Instruction {
                        result: Some(ValueId(0)),
                        result_type: Some(ValueType::Dynamic),
                        operation: Operation::Load {
                            place: Place::Global(0),
                        },
                        span: BytecodeSpan { start: 0, end: 1 },
                    },
                    instruction(
                        1,
                        Operation::Unary {
                            operation: UnaryOperation::IsNull,
                            value: ValueId(0),
                        },
                    ),
                    instruction(
                        2,
                        Operation::Unary {
                            operation: UnaryOperation::BooleanNot,
                            value: ValueId(1),
                        },
                    ),
                ],
                terminator: Terminator::Return { value: ValueId(2) },
            }],
        };
        let compiled = CompiledModule::compile(&MirModule {
            procedures: vec![procedure],
            ..Default::default()
        })
        .unwrap();
        assert!(compiled.stats().regions_compiled > 0);

        for (input, expected) in [
            (NativeValue::Null, 0.0),
            (NativeValue::String(17), 1.0),
            (NativeValue::Number(0.0), 1.0),
        ] {
            let mut fuel = 2;
            assert_eq!(
                compiled.poll_region(31, &[], 0, 1, vec![Some(input)], &[], &mut fuel),
                NativePoll::Complete(NativeValue::Number(expected))
            );
            assert_eq!(fuel, 0);
        }
    }

    #[test]
    fn reentry_region_preserves_null_argument_tag_in_deoptimization_spill() {
        let procedure = Procedure {
            id: 32,
            name: "dynamic_argument_spill".into(),
            argument_count: 1,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                exception: None,
                instructions: vec![
                    Instruction {
                        result: None,
                        result_type: None,
                        operation: Operation::OpenDream {
                            opcode: 0xff,
                            operands: vec![],
                            inputs: vec![],
                            output_count: 0,
                        },
                        span: BytecodeSpan { start: 0, end: 1 },
                    },
                    Instruction {
                        result: Some(ValueId(0)),
                        result_type: Some(ValueType::Dynamic),
                        operation: Operation::Load {
                            place: Place::Argument(0),
                        },
                        span: BytecodeSpan { start: 1, end: 2 },
                    },
                    instruction(
                        1,
                        Operation::Constant {
                            value: ConstantValue::Number(1.0),
                        },
                    ),
                    Instruction {
                        result: None,
                        result_type: None,
                        operation: Operation::Store {
                            place: Place::Global(0),
                            value: ValueId(1),
                        },
                        span: BytecodeSpan { start: 3, end: 4 },
                    },
                ],
                terminator: Terminator::Return { value: ValueId(1) },
            }],
        };
        let compiled = CompiledModule::compile(&MirModule {
            global_count: 1,
            procedures: vec![procedure],
            ..Default::default()
        })
        .unwrap();
        let mut fuel = 2;
        let NativePoll::HostRequest(continuation) = compiled.poll_region_partial_values(
            32,
            &[Some(NativeValue::Null)],
            0,
            1,
            Vec::new(),
            &[],
            &mut fuel,
        ) else {
            panic!("region must stop at the global store host request");
        };
        assert_eq!(continuation.spills[0], Some(NativeValue::Null));
    }

    #[test]
    fn dynamic_argument_is_null_fails_closed_with_payload_only_arguments() {
        let procedure = Procedure {
            id: 32,
            name: "dynamic_argument_is_null".into(),
            argument_count: 1,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                exception: None,
                instructions: vec![
                    Instruction {
                        result: Some(ValueId(0)),
                        result_type: Some(ValueType::Dynamic),
                        operation: Operation::Load {
                            place: Place::Argument(0),
                        },
                        span: BytecodeSpan { start: 0, end: 1 },
                    },
                    instruction(
                        1,
                        Operation::Unary {
                            operation: UnaryOperation::IsNull,
                            value: ValueId(0),
                        },
                    ),
                    instruction(
                        2,
                        Operation::Unary {
                            operation: UnaryOperation::BooleanNot,
                            value: ValueId(1),
                        },
                    ),
                    Instruction {
                        result: None,
                        result_type: None,
                        operation: Operation::Store {
                            place: Place::Global(0),
                            value: ValueId(2),
                        },
                        span: BytecodeSpan { start: 3, end: 4 },
                    },
                ],
                terminator: Terminator::Return { value: ValueId(2) },
            }],
        };
        let compiled = CompiledModule::compile(&MirModule {
            procedures: vec![procedure],
            ..Default::default()
        })
        .unwrap();
        assert!(!compiled.has_region(32, 0, 0));
        assert!(!compiled.has_region(32, 0, 1));
        let mut fuel = 2;
        assert_eq!(
            compiled.poll_region(
                32,
                &[0.0],
                0,
                1,
                vec![Some(NativeValue::Null)],
                &[],
                &mut fuel,
            ),
            NativePoll::NotCompiled
        );
        assert_eq!(fuel, 2);
    }

    #[test]
    fn reentry_region_uses_runtime_tag_for_dynamic_boolean_not() {
        let procedure = Procedure {
            id: 33,
            name: "dynamic_boolean_not".into(),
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
                    Instruction {
                        result: Some(ValueId(0)),
                        result_type: Some(ValueType::Dynamic),
                        operation: Operation::Load {
                            place: Place::Global(0),
                        },
                        span: BytecodeSpan { start: 0, end: 1 },
                    },
                    instruction(
                        1,
                        Operation::Unary {
                            operation: UnaryOperation::BooleanNot,
                            value: ValueId(0),
                        },
                    ),
                    instruction(
                        2,
                        Operation::Unary {
                            operation: UnaryOperation::Negate,
                            value: ValueId(1),
                        },
                    ),
                    Instruction {
                        result: None,
                        result_type: None,
                        operation: Operation::Store {
                            place: Place::Global(0),
                            value: ValueId(2),
                        },
                        span: BytecodeSpan { start: 3, end: 4 },
                    },
                ],
                terminator: Terminator::Return { value: ValueId(2) },
            }],
        };
        let compiled = CompiledModule::compile(&MirModule {
            procedures: vec![procedure],
            ..Default::default()
        })
        .unwrap();
        assert!(compiled.has_region(33, 0, 1));

        for (input, expected) in [
            (NativeValue::Null, -1.0),
            (NativeValue::String(17), 0.0),
            (NativeValue::Number(0.0), -1.0),
            (NativeValue::Number(2.0), 0.0),
        ] {
            let mut fuel = 2;
            let poll = compiled.poll_region(33, &[], 0, 1, vec![Some(input)], &[], &mut fuel);
            let NativePoll::HostRequest(continuation) = poll else {
                panic!("dynamic truthiness interval must request the global store: {poll:?}")
            };
            assert_eq!(continuation.instruction, 3);
            assert_eq!(continuation.spills[2], Some(NativeValue::Number(expected)));
            assert_eq!(fuel, 0);
        }
    }

    #[test]
    fn reentry_region_ignores_opaque_arguments_it_does_not_read() {
        let procedure = Procedure {
            id: 34,
            name: "opaque_unused_argument".into(),
            argument_count: 1,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                exception: None,
                instructions: vec![
                    Instruction {
                        result: Some(ValueId(0)),
                        result_type: Some(ValueType::Dynamic),
                        operation: Operation::Load {
                            place: Place::Global(0),
                        },
                        span: BytecodeSpan { start: 0, end: 1 },
                    },
                    instruction(
                        1,
                        Operation::Unary {
                            operation: UnaryOperation::BooleanNot,
                            value: ValueId(0),
                        },
                    ),
                    instruction(
                        2,
                        Operation::Unary {
                            operation: UnaryOperation::Negate,
                            value: ValueId(1),
                        },
                    ),
                ],
                terminator: Terminator::Return { value: ValueId(2) },
            }],
        };
        let compiled = CompiledModule::compile(&MirModule {
            procedures: vec![procedure],
            ..Default::default()
        })
        .unwrap();
        let mut fuel = 2;
        let poll = compiled.poll_region_partial_values(
            34,
            &[None],
            0,
            1,
            vec![Some(NativeValue::Null)],
            &[],
            &mut fuel,
        );
        assert_eq!(poll, NativePoll::Complete(NativeValue::Number(-1.0)));
        assert_eq!(fuel, 0);
    }

    #[test]
    fn guarded_reentry_divide_and_modulus_deopt_exactly_on_zero() {
        let procedure = |id, operation, rhs| Procedure {
            id,
            name: format!("guarded_{operation:?}"),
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
                    Instruction {
                        result: Some(ValueId(0)),
                        result_type: Some(ValueType::Dynamic),
                        operation: Operation::Load {
                            place: Place::Global(0),
                        },
                        span: BytecodeSpan { start: 0, end: 1 },
                    },
                    instruction(
                        1,
                        Operation::Constant {
                            value: ConstantValue::Number(7.0),
                        },
                    ),
                    instruction(
                        2,
                        Operation::Constant {
                            value: ConstantValue::Number(rhs),
                        },
                    ),
                    instruction(
                        3,
                        Operation::Binary {
                            operation,
                            lhs: ValueId(1),
                            rhs: ValueId(2),
                        },
                    ),
                ],
                terminator: Terminator::Return { value: ValueId(3) },
            }],
        };
        let compiled = CompiledModule::compile(&MirModule {
            global_count: 1,
            procedures: vec![
                procedure(40, BinaryOperation::Divide, 0.0),
                procedure(41, BinaryOperation::Divide, 2.0),
                procedure(42, BinaryOperation::Modulus, 4.0),
            ],
            ..Default::default()
        })
        .unwrap();

        let mut fuel = 3;
        let NativePoll::Deoptimized(continuation) =
            compiled.poll_region(40, &[], 0, 1, vec![], &[], &mut fuel)
        else {
            panic!("zero divisor must deopt to semantic MIR");
        };
        assert_eq!(continuation.instruction, 3);
        assert_eq!(continuation.spills[1], Some(NativeValue::Number(7.0)));
        assert_eq!(continuation.spills[2], Some(NativeValue::Number(0.0)));
        assert_eq!(continuation.spills.get(3), Some(&None));
        assert_eq!(fuel, 1, "the failed operation must refund its fuel");

        let mut fuel = 3;
        assert_eq!(
            compiled.poll_region(41, &[], 0, 1, vec![], &[], &mut fuel),
            NativePoll::Complete(NativeValue::Number(3.5))
        );
        let mut fuel = 3;
        assert_eq!(
            compiled.poll_region(42, &[], 0, 1, vec![], &[], &mut fuel),
            NativePoll::Complete(NativeValue::Number(3.0))
        );
    }

    #[test]
    fn mixed_region_publishes_host_request_without_calling_vm_state() {
        let procedure = Procedure {
            id: 43,
            name: "mixed_host_request".into(),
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
                    Instruction {
                        result: Some(ValueId(0)),
                        result_type: Some(ValueType::Dynamic),
                        operation: Operation::Load {
                            place: Place::Global(0),
                        },
                        span: BytecodeSpan { start: 0, end: 1 },
                    },
                    instruction(
                        1,
                        Operation::Constant {
                            value: ConstantValue::Number(6.0),
                        },
                    ),
                    instruction(
                        2,
                        Operation::Constant {
                            value: ConstantValue::Number(7.0),
                        },
                    ),
                    instruction(
                        3,
                        Operation::Binary {
                            operation: BinaryOperation::Multiply,
                            lhs: ValueId(1),
                            rhs: ValueId(2),
                        },
                    ),
                    Instruction {
                        result: Some(ValueId(4)),
                        result_type: Some(ValueType::Dynamic),
                        operation: Operation::Load {
                            place: Place::Global(1),
                        },
                        span: BytecodeSpan { start: 1, end: 2 },
                    },
                ],
                terminator: Terminator::Return { value: ValueId(4) },
            }],
        };
        let compiled = CompiledModule::compile(&MirModule {
            global_count: 2,
            procedures: vec![procedure],
            ..Default::default()
        })
        .unwrap();
        let mut fuel = 3;
        let NativePoll::HostRequest(request) =
            compiled.poll_region(43, &[], 0, 1, vec![None; 5], &[], &mut fuel)
        else {
            panic!("mixed region must publish its semantic boundary");
        };
        assert_eq!(request.instruction, 4);
        assert_eq!(
            request.host_request,
            Some(NativeHostRequest {
                block: 0,
                instruction: 4,
                terminator: false,
            })
        );
        assert_eq!(request.spills[3], Some(NativeValue::Number(42.0)));
        assert_eq!(fuel, 0);
    }

    #[test]
    fn lowers_dm_precision_math_bitnot_and_numeric_comparisons() {
        let unary_procedure = |id, operation| Procedure {
            id,
            name: format!("unary_{operation:?}"),
            argument_count: 1,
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
                        Operation::Load {
                            place: Place::Argument(0),
                        },
                    ),
                    instruction(
                        1,
                        Operation::Unary {
                            operation,
                            value: ValueId(0),
                        },
                    ),
                ],
                terminator: Terminator::Return { value: ValueId(1) },
            }],
        };
        let comparison = Procedure {
            id: 107,
            name: "less_equal".into(),
            argument_count: 2,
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
                        Operation::Load {
                            place: Place::Argument(0),
                        },
                    ),
                    instruction(
                        1,
                        Operation::Load {
                            place: Place::Argument(1),
                        },
                    ),
                    instruction(
                        2,
                        Operation::Binary {
                            operation: BinaryOperation::LessEqual,
                            lhs: ValueId(0),
                            rhs: ValueId(1),
                        },
                    ),
                ],
                terminator: Terminator::Return { value: ValueId(2) },
            }],
        };
        let compiled = CompiledModule::compile(&MirModule {
            procedures: vec![
                unary_procedure(100, UnaryOperation::Sin),
                unary_procedure(101, UnaryOperation::Cos),
                unary_procedure(102, UnaryOperation::ArcSin),
                unary_procedure(103, UnaryOperation::NaturalLog),
                unary_procedure(104, UnaryOperation::BitNot),
                comparison,
            ],
            ..Default::default()
        })
        .unwrap();

        assert_eq!(
            compiled.invoke_numbers(100, &[90.0]),
            Some(NativeValue::Number(1.0))
        );
        assert_eq!(
            compiled.invoke_numbers(101, &[0.0]),
            Some(NativeValue::Number(1.0))
        );
        assert_eq!(
            compiled.invoke_numbers(102, &[1.0]),
            Some(NativeValue::Number(90.0))
        );
        assert_eq!(
            compiled.invoke_numbers(103, &[1.0]),
            Some(NativeValue::Number(0.0))
        );
        assert_eq!(
            compiled.invoke_numbers(104, &[0.0]),
            Some(NativeValue::Number(16_777_215.0))
        );
        assert_eq!(
            compiled.invoke_numbers(107, &[2.0, 2.0]),
            Some(NativeValue::Number(1.0))
        );
        assert_eq!(
            compiled.invoke_numbers(107, &[3.0, 2.0]),
            Some(NativeValue::Number(0.0))
        );
    }

    #[test]
    fn retains_singleton_native_interval_between_semantic_operations() {
        let semantic = |result| Instruction {
            result: Some(ValueId(result)),
            result_type: Some(ValueType::Dynamic),
            operation: Operation::CreateList { values: vec![] },
            span: BytecodeSpan { start: 0, end: 1 },
        };
        let procedure = Procedure {
            id: 108,
            name: "mixed_semantic_interval".into(),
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
                    semantic(0),
                    instruction(
                        1,
                        Operation::Constant {
                            value: ConstantValue::Number(7.0),
                        },
                    ),
                    semantic(2),
                ],
                terminator: Terminator::Return { value: ValueId(1) },
            }],
        };
        let compiled = CompiledModule::compile(&MirModule {
            procedures: vec![procedure],
            ..Default::default()
        })
        .unwrap();

        assert!(compiled.has_region(108, 0, 1));
    }

    #[test]
    fn consolidates_redundant_singleton_intervals_per_procedure() {
        let semantic = |result| Instruction {
            result: Some(ValueId(result)),
            result_type: Some(ValueType::Dynamic),
            operation: Operation::CreateList { values: vec![] },
            span: BytecodeSpan { start: 0, end: 1 },
        };
        let procedure = Procedure {
            id: 109,
            name: "many_tiny_intervals".into(),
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
                    semantic(0),
                    instruction(
                        1,
                        Operation::Constant {
                            value: ConstantValue::Number(1.0),
                        },
                    ),
                    semantic(2),
                    instruction(
                        3,
                        Operation::Constant {
                            value: ConstantValue::Number(2.0),
                        },
                    ),
                    semantic(4),
                ],
                terminator: Terminator::Return { value: ValueId(3) },
            }],
        };
        let compiled = CompiledModule::compile_optimized(&MirModule {
            procedures: vec![procedure],
            ..Default::default()
        })
        .unwrap();

        assert!(compiled.has_region(109, 0, 1));
        assert!(!compiled.has_region(109, 0, 3));
        assert_eq!(compiled.stats().regions_compiled, 1);
        assert_eq!(compiled.stats().regions_skipped_unprofitable, 1);
        assert_eq!(compiled.compiled_count(), 1);
    }

    #[test]
    fn full_dispatcher_addresses_every_instruction_and_terminator() {
        let procedure = Procedure {
            id: 110,
            name: "full_dispatch".into(),
            argument_count: 0,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(7),
            blocks: vec![BasicBlock {
                id: BlockId(7),
                bytecode_offset: 41,
                parameters: vec![],
                exception: None,
                instructions: vec![
                    instruction(
                        0,
                        Operation::Constant {
                            value: ConstantValue::Number(1.0),
                        },
                    ),
                    instruction(
                        1,
                        Operation::CreateList {
                            values: vec![ValueId(0)],
                        },
                    ),
                ],
                terminator: Terminator::Return { value: ValueId(1) },
            }],
        };
        let compiled = CompiledModule::compile(&MirModule {
            procedures: vec![procedure],
            ..Default::default()
        })
        .unwrap();
        assert_eq!(compiled.full_resumable_count(), 1);
        assert_eq!(compiled.full_state_count(), 3);

        let mut extra_argument_fuel = 2;
        assert!(matches!(
            compiled.poll_full_values(
                110,
                &[NativeValue::String(9)],
                None,
                &mut extra_argument_fuel
            ),
            NativePoll::HostRequest(_)
        ));

        let mut fuel = 2;
        let NativePoll::HostRequest(mut continuation) =
            compiled.poll_full_values(110, &[], None, &mut fuel)
        else {
            panic!("full dispatcher must request its entry instruction");
        };
        assert_eq!(
            continuation.host_request,
            Some(NativeHostRequest {
                block: 7,
                instruction: 1,
                terminator: false,
            })
        );
        assert_eq!(continuation.spills[0], Some(NativeValue::Number(1.0)));
        assert_eq!(fuel, 1);

        continuation = compiled
            .complete_full_instruction(continuation, Some(NativeValue::List(9)))
            .expect("host result must advance to the terminator state");
        assert_eq!(continuation.spills[1], Some(NativeValue::List(9)));
        assert_eq!(
            compiled.poll_full_values(110, &[], Some(continuation), &mut fuel),
            NativePoll::Complete(NativeValue::List(9))
        );
        // Straight-line instructions share the procedure-entry safepoint;
        // only calls and loop backedges consume another quantum unit.
        assert_eq!(fuel, 1);
    }

    #[test]
    fn full_dispatcher_fuses_implicit_return_tuple_projection() {
        let procedure = Procedure {
            id: 111,
            name: "return_tuple_projection".into(),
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
                        Operation::OpenDream {
                            opcode: 0x06,
                            operands: vec![rustydream_ir::mir::OpenDreamOperand::Reference {
                                kind: 2,
                                payload: None,
                            }],
                            inputs: vec![],
                            output_count: 1,
                        },
                    ),
                    instruction(
                        1,
                        Operation::TupleElement {
                            tuple: ValueId(0),
                            index: 0,
                        },
                    ),
                ],
                terminator: Terminator::Return { value: ValueId(1) },
            }],
        };
        let compiled = CompiledModule::compile(&MirModule {
            procedures: vec![procedure],
            ..Default::default()
        })
        .unwrap();
        let mut continuation = compiled
            .begin_full_continuation(111, &[], 0, 0, false)
            .unwrap();
        assert!(compiled.synchronize_full_return_value(&mut continuation, NativeValue::List(42)));
        let mut fuel = 2;
        assert_eq!(
            compiled.poll_full_values(111, &[], Some(continuation), &mut fuel),
            NativePoll::Complete(NativeValue::List(42))
        );
        assert_eq!(fuel, 1);
    }

    #[test]
    fn full_dispatcher_fuses_terminal_implicit_return_load() {
        let procedure = Procedure {
            id: 112,
            name: "terminal_return_value".into(),
            argument_count: 0,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                exception: None,
                instructions: vec![instruction(
                    0,
                    Operation::OpenDream {
                        opcode: 0x06,
                        operands: vec![rustydream_ir::mir::OpenDreamOperand::Reference {
                            kind: 2,
                            payload: None,
                        }],
                        inputs: vec![],
                        output_count: 1,
                    },
                )],
                terminator: Terminator::Return { value: ValueId(0) },
            }],
        };
        let compiled = CompiledModule::compile(&MirModule {
            procedures: vec![procedure],
            ..Default::default()
        })
        .unwrap();
        let mut continuation = compiled
            .begin_full_continuation(112, &[], 0, 0, false)
            .unwrap();
        assert!(
            compiled
                .synchronize_full_return_value(&mut continuation, NativeValue::AssociativeList(84))
        );
        let mut fuel = 1;
        assert_eq!(
            compiled.poll_full_values(112, &[], Some(continuation), &mut fuel),
            NativePoll::CompleteImplicitReturn
        );
        assert_eq!(fuel, 0);
        assert!(compiled.full_direct_return_value_source(112, 0, 0));
    }

    #[test]
    fn oversized_procedure_is_lazily_promoted_to_generated_cfg() {
        let instructions = (0..70)
            .map(|index| Instruction {
                result: Some(ValueId(index)),
                result_type: Some(ValueType::Dynamic),
                operation: Operation::Load {
                    place: Place::Global(index),
                },
                span: BytecodeSpan {
                    start: index,
                    end: index + 1,
                },
            })
            .collect();
        let procedure = Procedure {
            id: 113,
            name: "lazy_large_cfg".into(),
            argument_count: 0,
            parameters: vec![],
            local_count: 0,
            entry: BlockId(0),
            blocks: vec![BasicBlock {
                id: BlockId(0),
                bytecode_offset: 0,
                parameters: vec![],
                exception: None,
                instructions,
                terminator: Terminator::Return { value: ValueId(69) },
            }],
        };
        let mut compiled = CompiledModule::compile_optimized_full_only(&MirModule {
            global_count: 70,
            procedures: vec![procedure.clone()],
            ..Default::default()
        })
        .unwrap();
        assert_eq!(
            compiled.full_resumable[&113].function as usize,
            full_runtime_site_trampoline as FullResumableFn as usize
        );
        assert!(compiled.promote_full_procedure(&procedure).unwrap());
        assert_ne!(
            compiled.full_resumable[&113].function as usize,
            full_runtime_site_trampoline as FullResumableFn as usize
        );
        assert!(!compiled.promote_full_procedure(&procedure).unwrap());
    }
}
