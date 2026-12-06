//! Deterministic stack interpreter for RustyDream's compiler-independent IR.
use rustydream_ir::{Constant, Instruction, Procedure, Program};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Number(f64),
    String(String),
    List(Vec<Value>),
    AssocList(DmList),
    Reference(Reference),
    Opaque(Constant),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Reference(pub u64);

/// DM lists retain insertion order and may associate a value with any key.
/// Linear lookup is intentional: DM keys include values which cannot implement
/// Rust's `Ord`/`Hash` contracts (notably floating point numbers).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DmList {
    entries: Vec<(Value, Value)>,
}
impl DmList {
    pub fn insert(&mut self, key: Value, value: Value) -> Option<Value> {
        if let Some((_, old)) = self
            .entries
            .iter_mut()
            .find(|(candidate, _)| *candidate == key)
        {
            return Some(std::mem::replace(old, value));
        }
        self.entries.push((key, value));
        None
    }
    pub fn get(&self, key: &Value) -> Option<&Value> {
        if let Some(index) = numeric_index(key) {
            return self.entries.get(index).map(|(entry_key, value)| {
                if matches!(entry_key,Value::Number(n) if *n == (index+1) as f64) {
                    value
                } else {
                    entry_key
                }
            });
        }
        self.entries
            .iter()
            .find(|(candidate, _)| candidate == key)
            .map(|(_, value)| value)
    }
    pub fn entries(&self) -> impl Iterator<Item = (&Value, &Value)> {
        self.entries.iter().map(|(k, v)| (k, v))
    }
    pub fn append(&mut self, value: Value) {
        self.entries
            .push((Value::Number((self.entries.len() + 1) as f64), value));
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    pub fn remove_value(&mut self, target: &Value) -> bool {
        let Some(index) = self.entries.iter().position(|(key, value)| {
            if matches!(key, Value::Number(_)) {
                value == target
            } else {
                key == target
            }
        }) else {
            return false;
        };
        self.entries.remove(index);
        for (offset, (key, _)) in self.entries.iter_mut().enumerate() {
            if matches!(key, Value::Number(_)) {
                *key = Value::Number((offset + 1) as f64);
            }
        }
        true
    }
}
impl From<Constant> for Value {
    fn from(v: Constant) -> Self {
        match v {
            Constant::Null => Self::Null,
            Constant::Number(v) => Self::Number(v),
            Constant::String(v) => Self::String(v),
            Constant::List(v) => Self::List(v.into_iter().map(Into::into).collect()),
            v => Self::Opaque(v),
        }
    }
}
impl Value {
    pub fn is_truthy(&self) -> bool {
        !matches!(self, Self::Null | Self::Number(0.0))
            && !matches!(self,Self::String(v) if v.is_empty())
    }
    /// Conservative coercion boundary. String-to-number details are not
    /// implemented until differential BYOND probes establish exact behavior.
    pub fn as_number(&self) -> Result<f64, VmError> {
        match self {
            Self::Number(v) => Ok(*v),
            Self::Null => Ok(0.0),
            _ => Err(VmError::TypeError("cannot coerce value to number")),
        }
    }
    fn text(&self) -> String {
        match self {
            Self::Null => String::new(),
            Self::Number(v) => v.to_string(),
            Self::String(v) => v.clone(),
            v => format!("{v:?}"),
        }
    }
}
pub type FiberId = u64;
#[derive(Clone, Debug, PartialEq)]
pub enum FiberState {
    Ready,
    Sleeping { until_tick: u64 },
    Complete(Value),
    Failed(VmError),
}
#[derive(Clone, Debug)]
pub struct Frame {
    pub procedure: u32,
    pub ip: usize,
    pub arguments: Vec<Value>,
    pub locals: Vec<Value>,
    pub stack: Vec<Value>,
    pub context: CallContext,
    handlers: Vec<ExceptionHandler>,
}
#[derive(Clone, Debug)]
struct ExceptionHandler {
    local: Option<usize>,
    target: usize,
    stack_depth: usize,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CallContext {
    pub src: Option<Reference>,
    pub usr: Option<Reference>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    pub reference: Reference,
    pub type_id: u32,
    pub fields: BTreeMap<String, Value>,
}
#[derive(Clone, Debug)]
struct RuntimeType {
    parent: Option<u32>,
    procedures: BTreeMap<String, Vec<u32>>,
    variables: BTreeMap<String, Value>,
}
enum CallArguments {
    Positional(Vec<Value>),
    Keyed(Vec<(Value, Value)>),
    ArgList(Value),
}
#[derive(Clone, Debug)]
pub struct Fiber {
    pub id: FiberId,
    pub frames: Vec<Frame>,
    pub state: FiberState,
}
#[derive(Clone, Debug, PartialEq)]
pub enum VmError {
    UnknownProcedure(u32),
    DuplicateProcedure(u32),
    InvalidOperand { opcode: String, index: usize },
    StackUnderflow,
    TypeError(&'static str),
    DivisionByZero,
    InvalidJump(usize),
    InvalidArgument(usize),
    InvalidLocal(usize),
    UnknownGlobal(String),
    UnknownOpcode(String),
    HostError(String),
    InstructionBudgetExceeded,
    UnknownType(u32),
    UnknownObject(Reference),
    DeletedObject(Reference),
    UnknownField(String),
    UnresolvedProcedure { type_id: u32, name: String },
    UnknownNamedArgument(String),
    UncaughtThrow(Value),
    MissingExceptionHandler,
    UnsupportedBuiltin(String),
}

/// Boundary between portable execution and world-specific effects.
pub trait Host {
    fn call(&mut self, name: &str, arguments: &[Value]) -> Result<Value, String>;
    fn resolve_procedure(
        &mut self,
        _name: &str,
        _src: Option<Reference>,
    ) -> Result<Option<u32>, String> {
        Ok(None)
    }
    fn call_typed(&mut self, name: &str, _: &[Value], _: u32) -> Result<Value, String> {
        Err(format!("unsupported typed host operation {name}"))
    }
}
pub struct NullHost;
impl Host for NullHost {
    fn call(&mut self, name: &str, _: &[Value]) -> Result<Value, String> {
        Err(format!("unknown host operation {name}"))
    }
}

pub struct Vm {
    procedures: BTreeMap<u32, Procedure>,
    globals: BTreeMap<String, Value>,
    fibers: BTreeMap<FiberId, Fiber>,
    ready: VecDeque<FiberId>,
    sleepers: BTreeMap<u64, VecDeque<FiberId>>,
    next_fiber: FiberId,
    tick: u64,
    instruction_budget: usize,
    types: BTreeMap<u32, RuntimeType>,
    objects: BTreeMap<Reference, Object>,
    deleted_objects: BTreeSet<Reference>,
    next_reference: u64,
}
impl Vm {
    pub fn try_new(program: Program) -> Result<Self, VmError> {
        let types = program
            .types
            .iter()
            .filter_map(|ty| {
                ty.id.map(|id| {
                    (
                        id,
                        RuntimeType {
                            parent: ty.parent_id,
                            procedures: ty.procedures.clone(),
                            variables: ty
                                .variables
                                .iter()
                                .map(|(name, value)| (name.clone(), value.clone().into()))
                                .collect(),
                        },
                    )
                })
            })
            .collect();
        let mut procedures = BTreeMap::new();
        for p in program.procedures {
            let id = p.id;
            if procedures.insert(id, p).is_some() {
                return Err(VmError::DuplicateProcedure(id));
            }
        }
        Ok(Self {
            procedures,
            globals: program
                .globals
                .into_iter()
                .map(|g| (g.name, g.value.into()))
                .collect(),
            fibers: BTreeMap::new(),
            ready: VecDeque::new(),
            sleepers: BTreeMap::new(),
            next_fiber: 0,
            tick: 0,
            instruction_budget: 100_000,
            types,
            objects: BTreeMap::new(),
            deleted_objects: BTreeSet::new(),
            next_reference: 1,
        })
    }
    pub fn new(program: Program) -> Self {
        Self::try_new(program).expect("invalid IR program")
    }
    pub fn set_instruction_budget(&mut self, n: usize) {
        self.instruction_budget = n;
    }
    pub fn tick(&self) -> u64 {
        self.tick
    }
    pub fn fiber(&self, id: FiberId) -> Option<&Fiber> {
        self.fibers.get(&id)
    }
    pub fn global(&self, n: &str) -> Option<&Value> {
        self.globals.get(n)
    }
    pub fn object(&self, reference: Reference) -> Option<&Object> {
        self.objects.get(&reference)
    }
    pub fn allocate(&mut self, type_id: u32) -> Result<Reference, VmError> {
        let fields = self.collect_type_fields(type_id)?;
        let reference = Reference(self.next_reference);
        self.next_reference += 1;
        self.objects.insert(
            reference,
            Object {
                reference,
                type_id,
                fields,
            },
        );
        Ok(reference)
    }
    pub fn delete(&mut self, reference: Reference) -> Result<Object, VmError> {
        if self.deleted_objects.contains(&reference) {
            return Err(VmError::DeletedObject(reference));
        }
        let object = self
            .objects
            .remove(&reference)
            .ok_or(VmError::UnknownObject(reference))?;
        self.deleted_objects.insert(reference);
        Ok(object)
    }
    pub fn get_field(&self, reference: Reference, name: &str) -> Result<&Value, VmError> {
        if self.deleted_objects.contains(&reference) {
            return Err(VmError::DeletedObject(reference));
        }
        self.objects
            .get(&reference)
            .ok_or(VmError::UnknownObject(reference))?
            .fields
            .get(name)
            .ok_or_else(|| VmError::UnknownField(name.into()))
    }
    pub fn set_field(
        &mut self,
        reference: Reference,
        name: &str,
        value: Value,
    ) -> Result<Value, VmError> {
        if self.deleted_objects.contains(&reference) {
            return Err(VmError::DeletedObject(reference));
        }
        let field = self
            .objects
            .get_mut(&reference)
            .ok_or(VmError::UnknownObject(reference))?
            .fields
            .get_mut(name)
            .ok_or_else(|| VmError::UnknownField(name.into()))?;
        Ok(std::mem::replace(field, value))
    }
    fn collect_type_fields(&self, type_id: u32) -> Result<BTreeMap<String, Value>, VmError> {
        let mut chain = vec![];
        let mut cursor = Some(type_id);
        let mut seen = BTreeSet::new();
        while let Some(id) = cursor {
            if !seen.insert(id) {
                return Err(VmError::UnknownType(id));
            }
            let ty = self.types.get(&id).ok_or(VmError::UnknownType(id))?;
            chain.push(id);
            cursor = ty.parent;
        }
        let mut fields = BTreeMap::new();
        for id in chain.into_iter().rev() {
            fields.extend(self.types[&id].variables.clone());
        }
        Ok(fields)
    }
    fn resolve_virtual(
        &self,
        type_id: u32,
        name: &str,
        skip_current: bool,
    ) -> Result<u32, VmError> {
        let mut cursor = Some(type_id);
        if skip_current {
            cursor = self
                .types
                .get(&type_id)
                .ok_or(VmError::UnknownType(type_id))?
                .parent;
        }
        while let Some(id) = cursor {
            let ty = self.types.get(&id).ok_or(VmError::UnknownType(id))?;
            if let Some(proc_id) = ty.procedures.get(name).and_then(|ids| ids.last()) {
                return Ok(*proc_id);
            }
            cursor = ty.parent;
        }
        Err(VmError::UnresolvedProcedure {
            type_id,
            name: name.into(),
        })
    }
    pub fn spawn(&mut self, procedure: u32, arguments: Vec<Value>) -> Result<FiberId, VmError> {
        self.spawn_with_context(procedure, arguments, CallContext::default())
    }
    pub fn spawn_with_context(
        &mut self,
        procedure: u32,
        arguments: Vec<Value>,
        context: CallContext,
    ) -> Result<FiberId, VmError> {
        let frame = self.frame(procedure, arguments, context)?;
        let id = self.next_fiber;
        self.next_fiber += 1;
        self.fibers.insert(
            id,
            Fiber {
                id,
                frames: vec![frame],
                state: FiberState::Ready,
            },
        );
        self.ready.push_back(id);
        Ok(id)
    }
    fn frame(
        &self,
        id: u32,
        mut arguments: Vec<Value>,
        context: CallContext,
    ) -> Result<Frame, VmError> {
        let p = self
            .procedures
            .get(&id)
            .ok_or(VmError::UnknownProcedure(id))?;
        arguments.resize(p.parameters.len(), Value::Null);
        Ok(Frame {
            procedure: id,
            ip: 0,
            arguments,
            locals: vec![Value::Null; p.locals.len()],
            stack: vec![],
            context,
            handlers: vec![],
        })
    }
    pub fn step_tick(&mut self) {
        self.step_tick_with_host(&mut NullHost)
    }
    pub fn step_tick_with_host(&mut self, host: &mut impl Host) {
        self.tick += 1;
        let future = self.sleepers.split_off(&(self.tick + 1));
        for (_, ids) in std::mem::replace(&mut self.sleepers, future) {
            for id in ids {
                if let Some(f) = self.fibers.get_mut(&id) {
                    f.state = FiberState::Ready;
                }
                self.ready.push_back(id);
            }
        }
        let count = self.ready.len();
        for _ in 0..count {
            if let Some(id) = self.ready.pop_front() {
                if let Err(e) = self.run(id, host) {
                    self.fibers.get_mut(&id).unwrap().state = FiberState::Failed(e);
                }
            }
        }
    }
    fn run(&mut self, id: FiberId, host: &mut impl Host) -> Result<(), VmError> {
        for _ in 0..self.instruction_budget {
            let (proc_id, ip) = {
                let f = self.cur(id)?;
                (f.procedure, f.ip)
            };
            let Some(ins) = self
                .procedures
                .get(&proc_id)
                .ok_or(VmError::UnknownProcedure(proc_id))?
                .instructions
                .get(ip)
                .cloned()
            else {
                if self.ret(id, Value::Null) {
                    return Ok(());
                }
                continue;
            };
            self.cur_mut(id)?.ip += 1;
            match ins.opcode.as_str() {
                "push_const" => self.push(id, decode_constant(&ins, 0)?.into())?,
                "pop" => {
                    self.pop(id)?;
                }
                "dup" => {
                    let v = self
                        .cur(id)?
                        .stack
                        .last()
                        .cloned()
                        .ok_or(VmError::StackUnderflow)?;
                    self.push(id, v)?;
                }
                "load_arg" => {
                    let n = usize_op(&ins, 0)?;
                    let v = self
                        .cur(id)?
                        .arguments
                        .get(n)
                        .cloned()
                        .ok_or(VmError::InvalidArgument(n))?;
                    self.push(id, v)?;
                }
                "load_local" => {
                    let n = usize_op(&ins, 0)?;
                    let v = self
                        .cur(id)?
                        .locals
                        .get(n)
                        .cloned()
                        .ok_or(VmError::InvalidLocal(n))?;
                    self.push(id, v)?;
                }
                "store_local" => {
                    let n = usize_op(&ins, 0)?;
                    let v = self.pop(id)?;
                    *self
                        .cur_mut(id)?
                        .locals
                        .get_mut(n)
                        .ok_or(VmError::InvalidLocal(n))? = v;
                }
                "load_global" => {
                    let n = str_op(&ins, 0)?;
                    let v = self
                        .globals
                        .get(n)
                        .cloned()
                        .ok_or_else(|| VmError::UnknownGlobal(n.into()))?;
                    self.push(id, v)?;
                }
                "store_global" => {
                    let n = str_op(&ins, 0)?.to_owned();
                    let v = self.pop(id)?;
                    if !self.globals.contains_key(&n) {
                        return Err(VmError::UnknownGlobal(n));
                    }
                    self.globals.insert(n, v);
                }
                "add" | "sub" | "mul" | "div" | "mod" => self.numeric(id, &ins.opcode)?,
                "bit_and" | "bit_or" | "bit_xor" | "shift_left" | "shift_right" => {
                    let rhs = self.number(id)? as i32;
                    let lhs = self.number(id)? as i32;
                    let value = match ins.opcode.as_str() {
                        "bit_and" => lhs & rhs,
                        "bit_or" => lhs | rhs,
                        "bit_xor" => lhs ^ rhs,
                        "shift_left" => lhs.wrapping_shl(rhs as u32),
                        _ => lhs.wrapping_shr(rhs as u32),
                    };
                    self.push(id, Value::Number(value as f64))?;
                }
                "bit_not" => {
                    let value = !(self.number(id)? as i32);
                    self.push(id, Value::Number(value as f64))?;
                }
                "pow" => {
                    let exponent = self.number(id)?;
                    let base = self.number(id)?;
                    self.push(id, Value::Number(base.powf(exponent)))?;
                }
                "abs" => {
                    let value = self.number(id)?.abs();
                    self.push(id, Value::Number(value))?;
                }
                "sqrt" => {
                    let value = self.number(id)?.sqrt();
                    self.push(id, Value::Number(value))?;
                }
                "sin" | "cos" | "tan" => {
                    let radians = self.number(id)?.to_radians();
                    let value = match ins.opcode.as_str() {
                        "sin" => radians.sin(),
                        "cos" => radians.cos(),
                        _ => radians.tan(),
                    };
                    self.push(id, Value::Number(value))?;
                }
                "asin" | "acos" => {
                    let value = self.number(id)?;
                    let degrees = (if ins.opcode == "asin" {
                        value.asin()
                    } else {
                        value.acos()
                    })
                    .to_degrees();
                    self.push(id, Value::Number(degrees))?;
                }
                "atan" => {
                    let value = self.number(id)?.atan().to_degrees();
                    self.push(id, Value::Number(value))?;
                }
                "atan2" => {
                    let rhs = self.number(id)?;
                    let lhs = self.number(id)?;
                    self.push(id, Value::Number(lhs.atan2(rhs).to_degrees()))?;
                }
                "is_null" => {
                    let value = self.pop(id)?;
                    let yes = self.value_is_null(&value);
                    self.push(id, Value::Number(yes as u8 as f64))?;
                }
                "length" => {
                    let value = self.pop(id)?;
                    let length = match value {
                        Value::Null => 0,
                        Value::String(text) => text.chars().count(),
                        Value::List(items) => items.len(),
                        Value::AssocList(list) => list.len(),
                        _ => return Err(VmError::TypeError("length expects text or list")),
                    };
                    self.push(id, Value::Number(length as f64))?;
                }
                "prob" | "log" => return Err(VmError::UnsupportedBuiltin(ins.opcode.clone())),
                "eq" | "ne" | "lt" | "le" | "gt" | "ge" => self.compare(id, &ins.opcode)?,
                "not" => {
                    let value = self.pop(id)?;
                    let v = !self.value_truthy(&value);
                    self.push(id, Value::Number(v as u8 as f64))?;
                }
                "neg" => {
                    let v = self.number(id)?;
                    self.push(id, Value::Number(-v))?;
                }
                "concat" => {
                    let b = self.pop(id)?.text();
                    let a = self.pop(id)?.text();
                    self.push(id, Value::String(a + &b))?;
                }
                "text2num" => {
                    let Value::String(text) = self.pop(id)? else {
                        return Err(VmError::TypeError("text2num expects string"));
                    };
                    self.push(id, text_to_number_observed(&text))?;
                }
                "jump" => self.jump(id, usize_op(&ins, 0)?)?,
                "jump_if_false" => {
                    let n = usize_op(&ins, 0)?;
                    let condition = self.pop(id)?;
                    if !self.value_truthy(&condition) {
                        self.jump(id, n)?;
                    }
                }
                "jump_if_null" => {
                    let target = usize_op(&ins, 0)?;
                    let value = self.pop(id)?;
                    if self.value_is_null(&value) {
                        self.jump(id, target)?;
                    }
                }
                "jump_if_null_keep" => {
                    let target = usize_op(&ins, 0)?;
                    let value = self.cur(id)?.stack.last().ok_or(VmError::StackUnderflow)?;
                    if self.value_is_null(value) {
                        self.jump(id, target)?;
                    } else {
                        self.pop(id)?;
                    }
                }
                "boolean_and" | "boolean_or" => {
                    let target = usize_op(&ins, 0)?;
                    let value = self.pop(id)?;
                    let truthy = self.value_truthy(&value);
                    let jump = if ins.opcode == "boolean_and" {
                        !truthy
                    } else {
                        truthy
                    };
                    if jump {
                        self.push(id, value)?;
                        self.jump(id, target)?;
                    }
                }
                "switch_case" => {
                    let target = usize_op(&ins, 0)?;
                    let case = self.pop(id)?;
                    let switch = self.pop(id)?;
                    if self.values_equal(&switch, &case) {
                        self.jump(id, target)?
                    } else {
                        self.push(id, switch)?
                    }
                }
                "switch_range" => {
                    let target = usize_op(&ins, 0)?;
                    let upper = self.number(id)?;
                    let lower = self.number(id)?;
                    let switch = self.pop(id)?;
                    let Value::Number(number) = switch else {
                        self.push(id, switch)?;
                        continue;
                    };
                    if number >= lower && number <= upper {
                        self.jump(id, target)?
                    } else {
                        self.push(id, Value::Number(number))?
                    }
                }
                "switch_float" => {
                    let constant = number_op(&ins, 0)?;
                    let target = usize_op(&ins, 1)?;
                    let value = self.pop(id)?;
                    if value == Value::Number(constant) {
                        self.jump(id, target)?
                    } else {
                        self.push(id, value)?
                    }
                }
                "switch_string" => {
                    let constant = str_op(&ins, 0)?;
                    let target = usize_op(&ins, 1)?;
                    let value = self.pop(id)?;
                    if matches!(&value,Value::String(text) if text==constant) {
                        self.jump(id, target)?
                    } else {
                        self.push(id, value)?
                    }
                }
                "try_begin" | "try_begin_no_value" => {
                    let (local, target) = if ins.opcode == "try_begin" {
                        (Some(usize_op(&ins, 0)?), usize_op(&ins, 1)?)
                    } else {
                        (None, usize_op(&ins, 0)?)
                    };
                    let depth = self.cur(id)?.stack.len();
                    self.cur_mut(id)?.handlers.push(ExceptionHandler {
                        local,
                        target,
                        stack_depth: depth,
                    });
                }
                "try_end" => {
                    self.cur_mut(id)?
                        .handlers
                        .pop()
                        .ok_or(VmError::MissingExceptionHandler)?;
                }
                "throw" => {
                    let value = self.pop(id)?;
                    if !self.raise(id, value.clone())? {
                        return Err(VmError::UncaughtThrow(value));
                    }
                }
                "call" => {
                    let p = u32_op(&ins, 0)?;
                    let args = self.args(id, usize_op(&ins, 1)?)?;
                    let context = self.cur(id)?.context.clone();
                    let f = self.frame(p, args, context)?;
                    self.fibers.get_mut(&id).unwrap().frames.push(f);
                }
                "dynamic_call" => {
                    let name = str_op(&ins, 0)?.to_owned();
                    let args = self.args(id, usize_op(&ins, 1)?)?;
                    let context = self.cur(id)?.context.clone();
                    let procedure = host
                        .resolve_procedure(&name, context.src)
                        .map_err(VmError::HostError)?
                        .ok_or_else(|| {
                            VmError::HostError(format!("unresolved procedure {name}"))
                        })?;
                    let frame = self.frame(procedure, args, context)?;
                    self.fibers.get_mut(&id).unwrap().frames.push(frame);
                }
                "call_ex" => {
                    let dispatch = str_op(&ins, 0)?.to_owned();
                    let source = str_op(&ins, 2)?.to_owned();
                    let raw = self.take_call_arguments(id, &source, usize_op(&ins, 3)?)?;
                    let context = self.cur(id)?.context.clone();
                    let (procedure, context) = match dispatch.as_str() {
                        "global" => (u32_op(&ins, 1)?, context),
                        "virtual" => {
                            let name = str_op(&ins, 1)?;
                            let reference = self.reference(id)?;
                            let type_id = self
                                .objects
                                .get(&reference)
                                .ok_or(VmError::UnknownObject(reference))?
                                .type_id;
                            let mut context = context;
                            context.src = Some(reference);
                            (self.resolve_virtual(type_id, name, false)?, context)
                        }
                        "parent" => {
                            let name = str_op(&ins, 1)?;
                            let reference = context
                                .src
                                .ok_or(VmError::TypeError("parent call requires src"))?;
                            let type_id = self
                                .objects
                                .get(&reference)
                                .ok_or(VmError::UnknownObject(reference))?
                                .type_id;
                            (self.resolve_virtual(type_id, name, true)?, context)
                        }
                        "dynamic" => {
                            let name = match self.pop(id)? {
                                Value::String(name) => name,
                                _ => {
                                    return Err(VmError::TypeError(
                                        "dynamic call requires procedure name",
                                    ));
                                }
                            };
                            let procedure = host
                                .resolve_procedure(&name, context.src)
                                .map_err(VmError::HostError)?
                                .ok_or_else(|| {
                                    VmError::HostError(format!("unresolved procedure {name}"))
                                })?;
                            (procedure, context)
                        }
                        _ => {
                            return Err(VmError::InvalidOperand {
                                opcode: ins.opcode.clone(),
                                index: 0,
                            });
                        }
                    };
                    let arguments = self.materialize_call_arguments(procedure, raw)?;
                    let frame = self.frame(procedure, arguments, context)?;
                    self.fibers.get_mut(&id).unwrap().frames.push(frame);
                }
                "spawn" => {
                    let p = u32_op(&ins, 0)?;
                    let args = self.args(id, usize_op(&ins, 1)?)?;
                    let context = self.cur(id)?.context.clone();
                    let child = self.spawn_with_context(p, args, context)?;
                    self.push(id, Value::Number(child as f64))?;
                }
                // `call` is the waiting form. This is the explicit non-waiting
                // form used after lowering a proc whose waitfor is false.
                "call_async" => {
                    let procedure = u32_op(&ins, 0)?;
                    let args = self.args(id, usize_op(&ins, 1)?)?;
                    let context = self.cur(id)?.context.clone();
                    let child = self.spawn_with_context(procedure, args, context)?;
                    self.ready.retain(|queued| *queued != child);
                    if let Err(error) = self.run(child, host) {
                        self.fibers.get_mut(&child).unwrap().state = FiberState::Failed(error);
                    }
                    let value = match &self.fibers[&child].state {
                        FiberState::Complete(value) => value.clone(),
                        _ => Value::Null,
                    };
                    self.push(id, value)?;
                }
                "load_src" | "load_usr" => {
                    let context = &self.cur(id)?.context;
                    let reference = if ins.opcode == "load_src" {
                        context.src
                    } else {
                        context.usr
                    };
                    self.push(id, reference.map(Value::Reference).unwrap_or(Value::Null))?;
                }
                "new_object" => {
                    let reference = self.allocate(u32_op(&ins, 0)?)?;
                    self.push(id, Value::Reference(reference))?;
                }
                "delete_object" => {
                    let reference = self.reference(id)?;
                    self.delete(reference)?;
                    self.push(id, Value::Null)?;
                }
                "load_field" => {
                    let name = str_op(&ins, 0)?.to_owned();
                    let reference = self.reference(id)?;
                    let value = self.get_field(reference, &name)?.clone();
                    self.push(id, value)?;
                }
                "store_field" => {
                    let name = str_op(&ins, 0)?.to_owned();
                    let value = self.pop(id)?;
                    let reference = self.reference(id)?;
                    self.set_field(reference, &name, value.clone())?;
                    self.push(id, value)?;
                }
                "call_virtual" => {
                    let name = str_op(&ins, 0)?.to_owned();
                    let args = self.args(id, usize_op(&ins, 1)?)?;
                    let reference = self.reference(id)?;
                    let type_id = self
                        .objects
                        .get(&reference)
                        .ok_or(VmError::UnknownObject(reference))?
                        .type_id;
                    let procedure = self.resolve_virtual(type_id, &name, false)?;
                    let mut context = self.cur(id)?.context.clone();
                    context.src = Some(reference);
                    let frame = self.frame(procedure, args, context)?;
                    self.fibers.get_mut(&id).unwrap().frames.push(frame);
                }
                "call_parent" => {
                    let name = str_op(&ins, 0)?.to_owned();
                    let args = self.args(id, usize_op(&ins, 1)?)?;
                    let context = self.cur(id)?.context.clone();
                    let reference = context
                        .src
                        .ok_or(VmError::TypeError("parent call requires src"))?;
                    let type_id = self
                        .objects
                        .get(&reference)
                        .ok_or(VmError::UnknownObject(reference))?
                        .type_id;
                    let procedure = self.resolve_virtual(type_id, &name, true)?;
                    let frame = self.frame(procedure, args, context)?;
                    self.fibers.get_mut(&id).unwrap().frames.push(frame);
                }
                "list_new" => {
                    let values = self.args(id, usize_op(&ins, 0)?)?;
                    let mut list = DmList::default();
                    for value in values {
                        list.append(value);
                    }
                    self.push(id, Value::AssocList(list))?;
                }
                "list_new_assoc" => {
                    let count = usize_op(&ins, 0)?;
                    let values =
                        self.args(id, count.checked_mul(2).ok_or(VmError::StackUnderflow)?)?;
                    let mut list = DmList::default();
                    for pair in values.chunks_exact(2) {
                        list.insert(pair[0].clone(), pair[1].clone());
                    }
                    self.push(id, Value::AssocList(list))?;
                }
                "list_get" => {
                    let key = self.pop(id)?;
                    let list = self.pop(id)?;
                    let value = match list {
                        Value::AssocList(list) => list.get(&key).cloned().unwrap_or(Value::Null),
                        Value::List(items) => numeric_index(&key)
                            .and_then(|index| items.get(index).cloned())
                            .unwrap_or(Value::Null),
                        _ => return Err(VmError::TypeError("expected list")),
                    };
                    self.push(id, value)?;
                }
                "list_set" => {
                    let value = self.pop(id)?;
                    let key = self.pop(id)?;
                    let mut list = self.pop(id)?;
                    match &mut list {
                        Value::AssocList(list) => {
                            list.insert(key, value);
                        }
                        Value::List(items) => {
                            let index = numeric_index(&key)
                                .ok_or(VmError::TypeError("invalid list index"))?;
                            *items
                                .get_mut(index)
                                .ok_or(VmError::TypeError("list index out of bounds"))? = value;
                        }
                        _ => return Err(VmError::TypeError("expected list")),
                    }
                    self.push(id, list)?;
                }
                "list_append" => {
                    let value = self.pop(id)?;
                    let mut list = self.pop(id)?;
                    match &mut list {
                        Value::AssocList(list) => list.append(value),
                        Value::List(items) => items.push(value),
                        _ => return Err(VmError::TypeError("expected list")),
                    }
                    self.push(id, list)?;
                }
                "list_remove" => {
                    let value = self.pop(id)?;
                    let mut list = self.pop(id)?;
                    match &mut list {
                        Value::AssocList(list) => {
                            list.remove_value(&value);
                        }
                        Value::List(items) => {
                            if let Some(index) = items.iter().position(|item| item == &value) {
                                items.remove(index);
                            }
                        }
                        _ => return Err(VmError::TypeError("expected list")),
                    }
                    self.push(id, list)?;
                }
                "host_call" => {
                    let n = str_op(&ins, 0)?.to_owned();
                    let args = self.args(id, usize_op(&ins, 1)?)?;
                    let v = host.call(&n, &args).map_err(VmError::HostError)?;
                    self.push(id, v)?;
                }
                "host_call_typed" => {
                    let name = str_op(&ins, 0)?.to_owned();
                    let arguments = self.args(id, usize_op(&ins, 1)?)?;
                    let value = host
                        .call_typed(&name, &arguments, u32_op(&ins, 2)?)
                        .map_err(VmError::HostError)?;
                    self.push(id, value)?;
                }
                "sleep" => {
                    let until_tick = self.tick + (usize_op(&ins, 0)? as u64).max(1);
                    self.fibers.get_mut(&id).unwrap().state = FiberState::Sleeping { until_tick };
                    self.sleepers.entry(until_tick).or_default().push_back(id);
                    return Ok(());
                }
                "return" => {
                    let v = self.cur_mut(id)?.stack.pop().unwrap_or(Value::Null);
                    if self.ret(id, v) {
                        return Ok(());
                    }
                }
                v => return Err(VmError::UnknownOpcode(v.into())),
            }
        }
        Err(VmError::InstructionBudgetExceeded)
    }
    fn cur(&self, id: FiberId) -> Result<&Frame, VmError> {
        self.fibers
            .get(&id)
            .and_then(|f| f.frames.last())
            .ok_or(VmError::StackUnderflow)
    }
    fn cur_mut(&mut self, id: FiberId) -> Result<&mut Frame, VmError> {
        self.fibers
            .get_mut(&id)
            .and_then(|f| f.frames.last_mut())
            .ok_or(VmError::StackUnderflow)
    }
    fn push(&mut self, id: FiberId, v: Value) -> Result<(), VmError> {
        self.cur_mut(id)?.stack.push(v);
        Ok(())
    }
    fn pop(&mut self, id: FiberId) -> Result<Value, VmError> {
        self.cur_mut(id)?.stack.pop().ok_or(VmError::StackUnderflow)
    }
    fn number(&mut self, id: FiberId) -> Result<f64, VmError> {
        self.pop(id)?.as_number()
    }
    fn reference(&mut self, id: FiberId) -> Result<Reference, VmError> {
        match self.pop(id)? {
            Value::Reference(reference) => Ok(reference),
            _ => Err(VmError::TypeError("expected object reference")),
        }
    }
    fn value_truthy(&self, value: &Value) -> bool {
        !matches!(value, Value::Reference(reference) if self.deleted_objects.contains(reference))
            && value.is_truthy()
    }
    fn value_is_null(&self, value: &Value) -> bool {
        matches!(value, Value::Null)
            | matches!(value,Value::Reference(reference) if self.deleted_objects.contains(reference))
    }
    fn args(&mut self, id: FiberId, n: usize) -> Result<Vec<Value>, VmError> {
        let s = &mut self.cur_mut(id)?.stack;
        if s.len() < n {
            return Err(VmError::StackUnderflow);
        }
        let at = s.len() - n;
        Ok(s.split_off(at))
    }
    fn take_call_arguments(
        &mut self,
        id: FiberId,
        source: &str,
        count: usize,
    ) -> Result<CallArguments, VmError> {
        match source {
            "positional" => Ok(CallArguments::Positional(self.args(id, count)?)),
            "keyed" => {
                let values = self.args(id, count.checked_mul(2).ok_or(VmError::StackUnderflow)?)?;
                Ok(CallArguments::Keyed(
                    values
                        .chunks_exact(2)
                        .map(|pair| (pair[0].clone(), pair[1].clone()))
                        .collect(),
                ))
            }
            "arglist" if count == 1 => Ok(CallArguments::ArgList(self.pop(id)?)),
            "implicit" if count == 0 => {
                Ok(CallArguments::Positional(self.cur(id)?.arguments.clone()))
            }
            _ => Err(VmError::InvalidOperand {
                opcode: "call_ex".into(),
                index: 2,
            }),
        }
    }
    fn materialize_call_arguments(
        &self,
        procedure: u32,
        raw: CallArguments,
    ) -> Result<Vec<Value>, VmError> {
        let parameters = &self
            .procedures
            .get(&procedure)
            .ok_or(VmError::UnknownProcedure(procedure))?
            .parameters;
        let mut result = vec![Value::Null; parameters.len()];
        let mut positional = 0;
        let entries: Vec<(Value, Value)> = match raw {
            CallArguments::Positional(values) => values
                .into_iter()
                .map(|value| (Value::Null, value))
                .collect(),
            CallArguments::Keyed(entries) => entries,
            CallArguments::ArgList(Value::AssocList(list)) => list
                .entries()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect(),
            CallArguments::ArgList(Value::List(values)) => values
                .into_iter()
                .map(|value| (Value::Null, value))
                .collect(),
            CallArguments::ArgList(_) => return Err(VmError::TypeError("arglist requires list")),
        };
        for (key, value) in entries {
            if key == Value::Null {
                if positional < result.len() {
                    result[positional] = value
                } else {
                    result.push(value)
                }
                positional += 1;
            } else {
                let Value::String(name) = key else {
                    return Err(VmError::TypeError("argument key must be string or null"));
                };
                let index = parameters
                    .iter()
                    .position(|parameter| parameter == &name)
                    .ok_or(VmError::UnknownNamedArgument(name))?;
                result[index] = value;
            }
        }
        Ok(result)
    }
    fn ret(&mut self, id: FiberId, v: Value) -> bool {
        let f = self.fibers.get_mut(&id).unwrap();
        f.frames.pop();
        if let Some(p) = f.frames.last_mut() {
            p.stack.push(v);
            false
        } else {
            f.state = FiberState::Complete(v);
            true
        }
    }
    fn raise(&mut self, id: FiberId, value: Value) -> Result<bool, VmError> {
        loop {
            let handler = self.cur_mut(id)?.handlers.pop();
            if let Some(handler) = handler {
                let procedure = self.cur(id)?.procedure;
                if handler.target > self.procedures[&procedure].instructions.len() {
                    return Err(VmError::InvalidJump(handler.target));
                }
                let frame = self.cur_mut(id)?;
                frame.stack.truncate(handler.stack_depth);
                if let Some(local) = handler.local {
                    *frame
                        .locals
                        .get_mut(local)
                        .ok_or(VmError::InvalidLocal(local))? = value;
                }
                frame.ip = handler.target;
                return Ok(true);
            }
            self.fibers.get_mut(&id).unwrap().frames.pop();
            if self.fibers[&id].frames.is_empty() {
                return Ok(false);
            }
        }
    }
    fn jump(&mut self, id: FiberId, n: usize) -> Result<(), VmError> {
        let p = self.cur(id)?.procedure;
        if n > self.procedures[&p].instructions.len() {
            return Err(VmError::InvalidJump(n));
        }
        self.cur_mut(id)?.ip = n;
        Ok(())
    }
    fn numeric(&mut self, id: FiberId, op: &str) -> Result<(), VmError> {
        let b = self.number(id)?;
        let a = self.number(id)?;
        let v = match op {
            "add" => a + b,
            "sub" => a - b,
            "mul" => a * b,
            "div" if b == 0. => return Err(VmError::DivisionByZero),
            "div" => a / b,
            "mod" if b == 0. => return Err(VmError::DivisionByZero),
            "mod" => a % b,
            _ => unreachable!(),
        };
        self.push(id, Value::Number(v))
    }
    fn compare(&mut self, id: FiberId, op: &str) -> Result<(), VmError> {
        let b = self.pop(id)?;
        let a = self.pop(id)?;
        let yes = match op {
            "eq" => self.values_equal(&a, &b),
            "ne" => !self.values_equal(&a, &b),
            "lt" | "le" | "gt" | "ge" => {
                let (Value::Number(a), Value::Number(b)) = (a, b) else {
                    return Err(VmError::TypeError("expected numbers"));
                };
                match op {
                    "lt" => a < b,
                    "le" => a <= b,
                    "gt" => a > b,
                    _ => a >= b,
                }
            }
            _ => unreachable!(),
        };
        self.push(id, Value::Number(yes as u8 as f64))
    }
    fn values_equal(&self, a: &Value, b: &Value) -> bool {
        match (a, b) {
            (Value::Reference(reference), Value::Null)
            | (Value::Null, Value::Reference(reference)) => {
                self.deleted_objects.contains(reference)
            }
            _ => a == b,
        }
    }
}
fn invalid(i: &Instruction, n: usize) -> VmError {
    VmError::InvalidOperand {
        opcode: i.opcode.clone(),
        index: n,
    }
}
fn numeric_index(value: &Value) -> Option<usize> {
    match value {
        Value::Number(number) if number.is_finite() && *number >= 1.0 && number.fract() == 0.0 => {
            Some(*number as usize - 1)
        }
        _ => None,
    }
}
/// Subset confirmed by the 516.1687 oracle: leading whitespace is ignored,
/// parsing stops at trailing junk, and text without a numeric prefix is null.
pub fn text_to_number_observed(text: &str) -> Value {
    let text = text.trim_start();
    let mut end = 0;
    let mut digit = false;
    let mut dot = false;
    for (index, ch) in text.char_indices() {
        if ch.is_ascii_digit() {
            digit = true;
            end = index + ch.len_utf8();
        } else if ch == '.' && !dot {
            dot = true;
            end = index + 1;
        } else if (ch == '+' || ch == '-') && index == 0 {
            end = 1;
        } else {
            break;
        }
    }
    if !digit {
        return Value::Null;
    }
    text[..end]
        .parse::<f64>()
        .map(Value::Number)
        .unwrap_or(Value::Null)
}
fn usize_op(i: &Instruction, n: usize) -> Result<usize, VmError> {
    i.operands
        .get(n)
        .and_then(|v| v.as_u64())
        .and_then(|v| usize::try_from(v).ok())
        .ok_or_else(|| invalid(i, n))
}
fn u32_op(i: &Instruction, n: usize) -> Result<u32, VmError> {
    i.operands
        .get(n)
        .and_then(|v| v.as_u64())
        .and_then(|v| u32::try_from(v).ok())
        .ok_or_else(|| invalid(i, n))
}
fn number_op(i: &Instruction, n: usize) -> Result<f64, VmError> {
    i.operands
        .get(n)
        .and_then(|value| value.as_f64())
        .ok_or_else(|| invalid(i, n))
}
fn str_op(i: &Instruction, n: usize) -> Result<&str, VmError> {
    i.operands
        .get(n)
        .and_then(|v| v.as_str())
        .ok_or_else(|| invalid(i, n))
}
fn decode_constant(i: &Instruction, n: usize) -> Result<Constant, VmError> {
    serde_json::from_value(i.operands.get(n).cloned().ok_or_else(|| invalid(i, n))?)
        .map_err(|_| invalid(i, n))
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use rustydream_ir::{Global, TypeDefinition};
    use serde_json::json;
    fn i(op: &str, a: Vec<serde_json::Value>) -> Instruction {
        Instruction {
            opcode: op.into(),
            operands: a,
        }
    }
    fn p(id: u32, np: usize, nl: usize, c: Vec<Instruction>) -> Procedure {
        Procedure {
            id,
            owner: None,
            name: format!("p{id}"),
            parameters: (0..np).map(|n| n.to_string()).collect(),
            locals: (0..nl).map(|n| n.to_string()).collect(),
            instructions: c,
            source: None,
            ..Procedure::default()
        }
    }
    fn n(v: f64) -> serde_json::Value {
        json!({"kind":"number","value":v})
    }
    #[test]
    fn frames_args_locals_calls() {
        let mut x = Program::default();
        x.procedures = vec![
            p(
                1,
                0,
                0,
                vec![
                    i("push_const", vec![n(6.)]),
                    i("call", vec![json!(2), json!(1)]),
                    i("return", vec![]),
                ],
            ),
            p(
                2,
                1,
                1,
                vec![
                    i("load_arg", vec![json!(0)]),
                    i("store_local", vec![json!(0)]),
                    i("load_local", vec![json!(0)]),
                    i("push_const", vec![n(7.)]),
                    i("mul", vec![]),
                    i("return", vec![]),
                ],
            ),
        ];
        let mut vm = Vm::new(x);
        let id = vm.spawn(1, vec![]).unwrap();
        vm.step_tick();
        assert_eq!(
            vm.fiber(id).unwrap().state,
            FiberState::Complete(Value::Number(42.))
        )
    }
    #[test]
    fn branches_globals() {
        let mut x = Program::default();
        x.globals.push(Global {
            id: None,
            name: "x".into(),
            value: Constant::Number(0.),
        });
        x.procedures.push(p(
            1,
            0,
            0,
            vec![
                i("push_const", vec![n(1.)]),
                i("jump_if_false", vec![json!(5)]),
                i("push_const", vec![n(9.)]),
                i("store_global", vec![json!("x")]),
                i("jump", vec![json!(6)]),
                i("push_const", vec![n(3.)]),
                i("load_global", vec![json!("x")]),
                i("return", vec![]),
            ],
        ));
        let mut vm = Vm::new(x);
        let id = vm.spawn(1, vec![]).unwrap();
        vm.step_tick();
        assert_eq!(vm.global("x"), Some(&Value::Number(9.)));
        assert_eq!(
            vm.fiber(id).unwrap().state,
            FiberState::Complete(Value::Number(9.))
        )
    }
    #[test]
    fn budget_and_fiber_isolation() {
        let mut x = Program::default();
        x.procedures = vec![
            p(1, 0, 0, vec![i("jump", vec![json!(0)])]),
            p(
                2,
                0,
                0,
                vec![i("push_const", vec![n(2.)]), i("return", vec![])],
            ),
        ];
        let mut vm = Vm::new(x);
        vm.set_instruction_budget(4);
        let bad = vm.spawn(1, vec![]).unwrap();
        let good = vm.spawn(2, vec![]).unwrap();
        vm.step_tick();
        assert_eq!(
            vm.fiber(bad).unwrap().state,
            FiberState::Failed(VmError::InstructionBudgetExceeded)
        );
        assert_eq!(
            vm.fiber(good).unwrap().state,
            FiberState::Complete(Value::Number(2.))
        )
    }
    struct H(Vec<Value>);
    impl Host for H {
        fn call(&mut self, n: &str, a: &[Value]) -> Result<Value, String> {
            assert_eq!(n, "emit");
            self.0.extend_from_slice(a);
            Ok(Value::String("ok".into()))
        }
    }
    #[test]
    fn host_effect() {
        let mut x = Program::default();
        x.procedures.push(p(
            1,
            0,
            0,
            vec![
                i("push_const", vec![n(4.)]),
                i("host_call", vec![json!("emit"), json!(1)]),
                i("return", vec![]),
            ],
        ));
        let mut vm = Vm::new(x);
        let id = vm.spawn(1, vec![]).unwrap();
        let mut h = H(vec![]);
        vm.step_tick_with_host(&mut h);
        assert_eq!(h.0, vec![Value::Number(4.)]);
        assert_eq!(
            vm.fiber(id).unwrap().state,
            FiberState::Complete(Value::String("ok".into()))
        )
    }
    #[test]
    fn sleep_resumes() {
        let mut x = Program::default();
        x.procedures.push(p(
            1,
            0,
            0,
            vec![
                i("sleep", vec![json!(2)]),
                i("push_const", vec![n(1.)]),
                i("return", vec![]),
            ],
        ));
        let mut vm = Vm::new(x);
        let id = vm.spawn(1, vec![]).unwrap();
        vm.step_tick();
        assert_eq!(
            vm.fiber(id).unwrap().state,
            FiberState::Sleeping { until_tick: 3 }
        );
        vm.step_tick();
        vm.step_tick();
        assert_eq!(
            vm.fiber(id).unwrap().state,
            FiberState::Complete(Value::Number(1.))
        )
    }

    #[test]
    fn associative_lists_preserve_order_and_replace_values() {
        let mut list = DmList::default();
        assert_eq!(
            list.insert(Value::String("a".into()), Value::Number(1.)),
            None
        );
        list.insert(Value::Number(2.), Value::String("b".into()));
        assert_eq!(
            list.insert(Value::String("a".into()), Value::Number(3.)),
            Some(Value::Number(1.))
        );
        assert_eq!(
            list.get(&Value::String("a".into())),
            Some(&Value::Number(3.))
        );
        assert_eq!(list.entries().count(), 2);
    }

    struct DispatchHost;
    impl Host for DispatchHost {
        fn call(&mut self, _: &str, _: &[Value]) -> Result<Value, String> {
            unreachable!()
        }
        fn resolve_procedure(
            &mut self,
            name: &str,
            src: Option<Reference>,
        ) -> Result<Option<u32>, String> {
            assert_eq!((name, src), ("describe", Some(Reference(7))));
            Ok(Some(2))
        }
    }
    #[test]
    fn dynamic_dispatch_and_context_are_explicit() {
        let mut program = Program::default();
        program.procedures = vec![
            p(
                1,
                0,
                0,
                vec![
                    i("dynamic_call", vec![json!("describe"), json!(0)]),
                    i("return", vec![]),
                ],
            ),
            p(2, 0, 0, vec![i("load_src", vec![]), i("return", vec![])]),
        ];
        let mut vm = Vm::new(program);
        let id = vm
            .spawn_with_context(
                1,
                vec![],
                CallContext {
                    src: Some(Reference(7)),
                    usr: Some(Reference(8)),
                },
            )
            .unwrap();
        vm.step_tick_with_host(&mut DispatchHost);
        assert_eq!(
            vm.fiber(id).unwrap().state,
            FiberState::Complete(Value::Reference(Reference(7)))
        );
    }

    #[test]
    fn coercion_boundary_is_conservative() {
        assert_eq!(Value::Null.as_number(), Ok(0.));
        assert!(matches!(
            Value::String("1".into()).as_number(),
            Err(VmError::TypeError(_))
        ));
    }

    fn object_program() -> Program {
        let mut base_procs = BTreeMap::new();
        base_procs.insert("describe".into(), vec![2]);
        let mut child_procs = BTreeMap::new();
        child_procs.insert("describe".into(), vec![3]);
        let mut base_vars = BTreeMap::new();
        base_vars.insert("name".into(), Constant::String("base".into()));
        let mut child_vars = BTreeMap::new();
        child_vars.insert("score".into(), Constant::Number(1.));
        Program {
            types: vec![
                TypeDefinition {
                    id: Some(1),
                    path: "/datum".into(),
                    variables: base_vars,
                    procedures: base_procs,
                    ..TypeDefinition::default()
                },
                TypeDefinition {
                    id: Some(2),
                    path: "/datum/child".into(),
                    parent_id: Some(1),
                    variables: child_vars,
                    procedures: child_procs,
                    ..TypeDefinition::default()
                },
            ],
            procedures: vec![
                p(
                    1,
                    0,
                    0,
                    vec![
                        i("new_object", vec![json!(2)]),
                        i("dup", vec![]),
                        i("call_virtual", vec![json!("describe"), json!(0)]),
                        i("return", vec![]),
                    ],
                ),
                p(
                    2,
                    0,
                    0,
                    vec![
                        i(
                            "push_const",
                            vec![serde_json::to_value(Constant::String("base".into())).unwrap()],
                        ),
                        i("return", vec![]),
                    ],
                ),
                p(
                    3,
                    0,
                    0,
                    vec![
                        i("call_parent", vec![json!("describe"), json!(0)]),
                        i(
                            "push_const",
                            vec![serde_json::to_value(Constant::String(" child".into())).unwrap()],
                        ),
                        i("concat", vec![]),
                        i("return", vec![]),
                    ],
                ),
            ],
            ..Program::default()
        }
    }
    #[test]
    fn type_inheritance_fields_virtual_and_parent_dispatch() {
        let mut vm = Vm::new(object_program());
        let id = vm.spawn(1, vec![]).unwrap();
        vm.step_tick();
        assert_eq!(
            vm.fiber(id).unwrap().state,
            FiberState::Complete(Value::String("base child".into()))
        );
        let reference = Reference(1);
        assert_eq!(
            vm.get_field(reference, "name"),
            Ok(&Value::String("base".into()))
        );
        assert_eq!(
            vm.set_field(reference, "score", Value::Number(9.)),
            Ok(Value::Number(1.))
        );
        assert_eq!(vm.delete(reference).unwrap().type_id, 2);
        assert_eq!(
            vm.get_field(reference, "score"),
            Err(VmError::DeletedObject(reference))
        );
    }

    #[test]
    fn list_instructions_preserve_order_and_associations() {
        let code = vec![
            i("push_const", vec![n(10.)]),
            i("push_const", vec![n(20.)]),
            i("list_new", vec![json!(2)]),
            i("push_const", vec![n(2.)]),
            i("list_get", vec![]),
            i("return", vec![]),
        ];
        let mut program = Program::default();
        program.procedures.push(p(1, 0, 0, code));
        let mut vm = Vm::new(program);
        let id = vm.spawn(1, vec![]).unwrap();
        vm.step_tick();
        assert_eq!(
            vm.fiber(id).unwrap().state,
            FiberState::Complete(Value::Number(20.))
        );
    }

    #[test]
    fn observed_non_waiting_call_runs_until_its_first_yield() {
        let mut program = Program::default();
        program.procedures = vec![
            p(
                1,
                0,
                0,
                vec![
                    i("call_async", vec![json!(2), json!(0)]),
                    i("return", vec![]),
                ],
            ),
            p(
                2,
                0,
                0,
                vec![i("push_const", vec![n(7.)]), i("return", vec![])],
            ),
            p(
                3,
                0,
                0,
                vec![
                    i("sleep", vec![json!(1)]),
                    i("push_const", vec![n(8.)]),
                    i("return", vec![]),
                ],
            ),
        ];
        let mut vm = Vm::new(program);
        let parent = vm.spawn(1, vec![]).unwrap();
        vm.step_tick();
        assert_eq!(
            vm.fiber(parent).unwrap().state,
            FiberState::Complete(Value::Number(7.))
        );
        assert_eq!(
            vm.fiber(1).unwrap().state,
            FiberState::Complete(Value::Number(7.))
        );

        let mut delayed = Program::default();
        delayed.procedures = vec![
            p(
                1,
                0,
                0,
                vec![
                    i("call_async", vec![json!(3), json!(0)]),
                    i("return", vec![]),
                ],
            ),
            p(
                3,
                0,
                0,
                vec![
                    i("sleep", vec![json!(1)]),
                    i("push_const", vec![n(8.)]),
                    i("return", vec![]),
                ],
            ),
        ];
        // Preserve the original procedure id 3; a yielding async call returns null.
        let mut vm = Vm::new(delayed);
        let parent = vm.spawn(1, vec![]).unwrap();
        vm.step_tick();
        assert_eq!(
            vm.fiber(parent).unwrap().state,
            FiberState::Complete(Value::Null)
        );
        assert!(matches!(
            vm.fiber(1).unwrap().state,
            FiberState::Sleeping { .. }
        ));
    }

    #[test]
    fn observed_byond_list_numeric_view_exposes_associative_keys() {
        let mut list = DmList::default();
        list.append(Value::String("first".into()));
        list.append(Value::String("second".into()));
        list.insert(
            Value::String("name".into()),
            Value::String("associated".into()),
        );
        list.insert(Value::Number(2.), Value::String("replaced".into()));
        assert_eq!(list.len(), 3);
        assert_eq!(
            list.get(&Value::Number(3.)),
            Some(&Value::String("name".into()))
        );
        list.append(Value::String("third".into()));
        assert_eq!(
            list.get(&Value::Number(4.)),
            Some(&Value::String("third".into()))
        );
        assert!(list.remove_value(&Value::String("replaced".into())));
        assert_eq!(
            list.get(&Value::Number(2.)),
            Some(&Value::String("name".into()))
        );
    }

    #[test]
    fn observed_deleted_references_compare_and_branch_as_null() {
        let mut vm = Vm::new(object_program());
        let reference = vm.allocate(1).unwrap();
        vm.delete(reference).unwrap();
        assert!(!vm.value_truthy(&Value::Reference(reference)));
        assert!(vm.values_equal(&Value::Reference(reference), &Value::Null));
    }
    #[test]
    fn observed_text2num_accepts_prefix_and_rejects_empty_text() {
        assert_eq!(text_to_number_observed(""), Value::Null);
        assert_eq!(text_to_number_observed(" "), Value::Null);
        assert_eq!(text_to_number_observed(" 12.5 "), Value::Number(12.5));
        assert_eq!(text_to_number_observed("12x"), Value::Number(12.));
    }
    #[test]
    fn call_ex_materializes_keyed_arglist_and_implicit_arguments() {
        let callee = p(
            2,
            2,
            0,
            vec![
                i("load_arg", vec![json!(0)]),
                i("load_arg", vec![json!(1)]),
                i("add", vec![]),
                i("return", vec![]),
            ],
        );
        let keyed = p(
            1,
            0,
            0,
            vec![
                i(
                    "push_const",
                    vec![serde_json::to_value(Constant::Null).unwrap()],
                ),
                i("push_const", vec![n(3.)]),
                i(
                    "push_const",
                    vec![serde_json::to_value(Constant::String("1".into())).unwrap()],
                ),
                i("push_const", vec![n(4.)]),
                i(
                    "call_ex",
                    vec![json!("global"), json!(2), json!("keyed"), json!(2)],
                ),
                i("return", vec![]),
            ],
        );
        let mut program = Program::default();
        program.procedures = vec![keyed, callee.clone()];
        let mut vm = Vm::new(program);
        let id = vm.spawn(1, vec![]).unwrap();
        vm.step_tick();
        assert_eq!(
            vm.fiber(id).unwrap().state,
            FiberState::Complete(Value::Number(7.))
        );

        let implicit = p(
            1,
            2,
            0,
            vec![
                i(
                    "call_ex",
                    vec![json!("global"), json!(2), json!("implicit"), json!(0)],
                ),
                i("return", vec![]),
            ],
        );
        let mut program = Program::default();
        program.procedures = vec![implicit, callee];
        let mut vm = Vm::new(program);
        let id = vm
            .spawn(1, vec![Value::Number(5.), Value::Number(6.)])
            .unwrap();
        vm.step_tick();
        assert_eq!(
            vm.fiber(id).unwrap().state,
            FiberState::Complete(Value::Number(11.))
        );

        let arglist = p(
            1,
            0,
            0,
            vec![
                i(
                    "push_const",
                    vec![serde_json::to_value(Constant::Null).unwrap()],
                ),
                i("push_const", vec![n(2.)]),
                i(
                    "push_const",
                    vec![serde_json::to_value(Constant::String("1".into())).unwrap()],
                ),
                i("push_const", vec![n(8.)]),
                i("list_new_assoc", vec![json!(2)]),
                i(
                    "call_ex",
                    vec![json!("global"), json!(2), json!("arglist"), json!(1)],
                ),
                i("return", vec![]),
            ],
        );
        let mut program = Program::default();
        program.procedures = vec![
            arglist,
            p(
                2,
                2,
                0,
                vec![
                    i("load_arg", vec![json!(0)]),
                    i("load_arg", vec![json!(1)]),
                    i("add", vec![]),
                    i("return", vec![]),
                ],
            ),
        ];
        let mut vm = Vm::new(program);
        let id = vm.spawn(1, vec![]).unwrap();
        vm.step_tick();
        assert_eq!(
            vm.fiber(id).unwrap().state,
            FiberState::Complete(Value::Number(10.))
        );
    }
    #[test]
    fn boolean_and_switch_restore_the_documented_stack_values() {
        let code = vec![
            i("push_const", vec![n(0.)]),
            i("boolean_and", vec![json!(4)]),
            i("push_const", vec![n(99.)]),
            i("return", vec![]),
            i("return", vec![]),
        ];
        let mut program = Program::default();
        program.procedures.push(p(1, 0, 0, code));
        let mut vm = Vm::new(program);
        let id = vm.spawn(1, vec![]).unwrap();
        vm.step_tick();
        assert_eq!(
            vm.fiber(id).unwrap().state,
            FiberState::Complete(Value::Number(0.))
        );

        let code = vec![
            i("push_const", vec![n(2.)]),
            i("push_const", vec![n(1.)]),
            i("switch_case", vec![json!(5)]),
            i("return", vec![]),
            i("pop", vec![]),
            i("push_const", vec![n(8.)]),
            i("return", vec![]),
        ];
        let mut program = Program::default();
        program.procedures.push(p(1, 0, 0, code));
        let mut vm = Vm::new(program);
        let id = vm.spawn(1, vec![]).unwrap();
        vm.step_tick();
        assert_eq!(
            vm.fiber(id).unwrap().state,
            FiberState::Complete(Value::Number(2.))
        );
    }
    #[test]
    fn thrown_values_unwind_to_nearest_handler_and_isolate_fibers() {
        let catcher = p(
            1,
            0,
            1,
            vec![
                i("try_begin", vec![json!(0), json!(4)]),
                i("push_const", vec![n(9.)]),
                i("throw", vec![]),
                i("try_end", vec![]),
                i("load_local", vec![json!(0)]),
                i("return", vec![]),
            ],
        );
        let uncaught = p(
            2,
            0,
            0,
            vec![i("push_const", vec![n(3.)]), i("throw", vec![])],
        );
        let mut program = Program::default();
        program.procedures = vec![catcher, uncaught];
        let mut vm = Vm::new(program);
        let good = vm.spawn(1, vec![]).unwrap();
        let bad = vm.spawn(2, vec![]).unwrap();
        vm.step_tick();
        assert_eq!(
            vm.fiber(good).unwrap().state,
            FiberState::Complete(Value::Number(9.))
        );
        assert_eq!(
            vm.fiber(bad).unwrap().state,
            FiberState::Failed(VmError::UncaughtThrow(Value::Number(3.)))
        );

        let caller = p(
            1,
            0,
            1,
            vec![
                i("try_begin", vec![json!(0), json!(4)]),
                i("call", vec![json!(2), json!(0)]),
                i("try_end", vec![]),
                i("return", vec![]),
                i("load_local", vec![json!(0)]),
                i("return", vec![]),
            ],
        );
        let child = p(
            2,
            0,
            0,
            vec![i("push_const", vec![n(12.)]), i("throw", vec![])],
        );
        let mut program = Program::default();
        program.procedures = vec![caller, child];
        let mut vm = Vm::new(program);
        let fiber = vm.spawn(1, vec![]).unwrap();
        vm.step_tick();
        assert_eq!(
            vm.fiber(fiber).unwrap().state,
            FiberState::Complete(Value::Number(12.))
        );
    }
}
