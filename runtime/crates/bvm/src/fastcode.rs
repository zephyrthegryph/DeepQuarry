//! The decoded form of a proc: one [`Fast`] per instruction, built once per proc at its first run and kept with the proc.
//!
//! The image keeps BYOND's instructions (opcode + operand vector, variable operands as `VarRef` trees); executing one walks
//! the tree (`read_var` -> `read_var_raw` -> `SetCache` -> `Field`), builds a `Place` for a write and threads a `Result` through
//! each level. The decoded array is total: every instruction has an entry, so [`Vm::run`] has one path. The common shapes
//! have their own resolved form (a local's index, a field read's receiver, name and own field-cache entry, a jump's target and
//! whether it is a loop back-edge, a global proc's id and argument count, a number constant); every other instruction is
//! [`Fast::Generic`], which runs `exec` on the original instruction, so its behaviour is defined in one place. Debug markers
//! are [`Fast::Nop`]. Each specialised form does exactly what `exec` does for its shape, and where a form only covers the
//! number case (comparisons, arithmetic, `++`, `+=`, `for (x in a to b)`), any other operand runs `exec` unchanged (the
//! conformance corpora and the boot's test match check it), including the Cache register a `SetCache` leaves behind and the
//! deleted-object read as null.
//!
//! [`Vm::step`] runs one decoded instruction and says how the loop goes on ([`Flow`]): the same frame, a loop back-edge (where
//! the loop charges its budget and answers a stall dump), or a frame change (a call, a return, any `exec`). Nothing is
//! checked per instruction beyond the decoded entry itself; `BVM_PROFILE` times decoded and generic instructions alike, by opcode,
//! in a second copy of the loop.

use std::sync::Arc;

use rustydream_image::{Insn, Operand, ProcId, StrId, VarRef};

use crate::host::Host;
use crate::value::Value;
use crate::vm::{Fiber, RetMode, Step, Trap, Vm};

/// How the interpreter loop continues after one decoded instruction.
pub(crate) enum Flow {
    /// The same frame, the next instruction.
    Same,
    /// A loop back-edge was taken: the loop charges its budget here.
    Back,
    /// The frame may have changed (a call, a return, an `exec`d instruction), or the fiber stops: `Ok(Step::Next)` carries on.
    Out(Result<Step, Trap>),
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Fast {
    /// Run the instruction through `exec`.
    Generic,
    /// DbgFile / DbgLine: no effect.
    Nop,
    /// SetVar (pop) to an argument.
    SetArg(u32),
    /// GetVar / SetVar of `.`, `src`, a global.
    GetDot,
    SetDot,
    GetSrc,
    GetGlobal(u32),
    SetGlobal(u32),
    /// GetVar of a local / an argument.
    GetLocal(u32),
    GetArg(u32),
    /// SetVar (pop) to a local.
    SetLocal(u32),
    /// GetVar `l.name` / `a.name` / `src.name` (`SetCache(x, Field(name))`) and `name` of the Cache register (`Field(name)`).
    GetLocalField { local: u32, name: StrId, site: u32 },
    GetArgField { arg: u32, name: StrId, site: u32 },
    GetSrcField { name: StrId, site: u32 },
    GetCacheField { name: StrId, site: u32 },
    /// SetVar (pop) of the same shapes.
    SetLocalField { local: u32, name: StrId, site: u32 },
    SetSrcField { name: StrId, site: u32 },
    SetCacheField { name: StrId, site: u32 },
    /// PushInt.
    PushNum(f32),
    /// Jmp, Jnz, Jz (to a target in the proc); a backward Jmp / JmpLoop is a loop back-edge.
    Jmp(u32),
    JmpBack(u32),
    Jnz(u32),
    Jz(u32),
    /// Test: pop, set the flag to its truth.
    Test,
    /// PushVal of a constant number, null or text.
    PushNull,
    PushStr(StrId),
    /// Not, IsNull (pop one, push a boolean).
    Not,
    IsNull,
    /// JmpOr / JmpAnd: a truthy (falsy) top jumps keeping it, else it is dropped.
    JmpOr(u32),
    JmpAnd(u32),
    /// Ret (pop the value) and End.
    Ret,
    End,
    /// Pop, PopN.
    Pop,
    PopN(u32),
    /// Teq / CmpText (pop the right operand, keep the left, set the flag), Tne.
    Teq,
    Tne,
    /// Tlt, Tgt, Tle, Tge (the opcode): numbers compare here, anything else through `compare`.
    Cmp(u16),
    /// Add, Sub, Mul, Div (the opcode): numbers here, anything else through `binary`.
    Arith(u16),
    /// PreInc..Dec (the opcode) of a local holding a number; anything else through `exec`.
    IncLocal { local: u32, op: u16 },
    /// AugAdd / AugSub (the opcode) of a local, both numbers; anything else through `exec`.
    AugLocal { local: u32, op: u16 },
    /// Check2Numbers.
    Check2,
    /// ForRange into a local (`for(var/i in a to b)`); `exit` is the loop's end.
    ForRangeLocal { exit: u32, local: u32 },
    /// CallGlob with a plain argument count.
    CallGlob { proc: u32, n: u32 },
}

/// Where a fast field access receives its object.
enum Recv {
    Local(u32),
    Arg(u32),
    Src,
    Cache,
}

impl Vm {
    /// The pre-decoded code of `proc` (built on first use).
    pub(crate) fn fast_code(&mut self, proc: ProcId) -> Arc<[Fast]> {
        let i = proc.index();
        if i >= self.fast.len() {
            self.fast.resize(i + 1, None);
        }
        if let Some(f) = &self.fast[i] {
            return f.clone();
        }
        let image = self.image.clone();
        let code = &image.procs[i].code;
        let mut out = Vec::with_capacity(code.len());
        for (at, insn) in code.iter().enumerate() {
            out.push(self.decode_fast(insn, at, code.len()));
        }
        let f: Arc<[Fast]> = out.into();
        self.fast[i] = Some(f.clone());
        f
    }

    fn new_site(&mut self) -> u32 {
        let s = self.field_ic.len() as u32;
        self.field_ic.push(crate::fieldic::IcEntry::default());
        s
    }

    fn decode_fast(&mut self, insn: &Insn, at: usize, len: usize) -> Fast {
        let tgt = |insn: &Insn| match insn.operands.first() {
            Some(Operand::Target(t)) if (*t as usize) <= len => Some(*t),
            _ => None,
        };
        let local_operand = |insn: &Insn, i: usize| match insn.operands.get(i) {
            Some(Operand::Var(VarRef::Local(l))) => Some(*l),
            _ => None,
        };
        match insn.opcode {
            0x84 | 0x85 => Fast::Nop,
            0x33 | 0x34 => {
                let Some(Operand::Var(v)) = insn.operands.first() else { return Fast::Generic };
                let get = insn.opcode == 0x33;
                let field = match v {
                    VarRef::Local(l) => return if get { Fast::GetLocal(*l) } else { Fast::SetLocal(*l) },
                    VarRef::Arg(a) => return if get { Fast::GetArg(*a) } else { Fast::SetArg(*a) },
                    VarRef::Dot => return if get { Fast::GetDot } else { Fast::SetDot },
                    VarRef::Src if get => return Fast::GetSrc,
                    VarRef::Global(g) => return if get { Fast::GetGlobal(g.index() as u32) } else { Fast::SetGlobal(g.index() as u32) },
                    VarRef::Field(n) => (Recv::Cache, *n),
                    VarRef::SetCache(a, b) => match (a.as_ref(), b.as_ref()) {
                        (VarRef::Local(l), VarRef::Field(n)) => (Recv::Local(*l), *n),
                        (VarRef::Arg(x), VarRef::Field(n)) => (Recv::Arg(*x), *n),
                        (VarRef::Src, VarRef::Field(n)) => (Recv::Src, *n),
                        _ => return Fast::Generic,
                    },
                    _ => return Fast::Generic,
                };
                let site = self.new_site();
                match (get, field) {
                    (true, (Recv::Local(local), name)) => Fast::GetLocalField { local, name, site },
                    (true, (Recv::Arg(arg), name)) => Fast::GetArgField { arg, name, site },
                    (true, (Recv::Src, name)) => Fast::GetSrcField { name, site },
                    (true, (Recv::Cache, name)) => Fast::GetCacheField { name, site },
                    (false, (Recv::Local(local), name)) => Fast::SetLocalField { local, name, site },
                    (false, (Recv::Src, name)) => Fast::SetSrcField { name, site },
                    (false, (Recv::Cache, name)) => Fast::SetCacheField { name, site },
                    (false, (Recv::Arg(_), _)) => Fast::Generic,
                }
            }
            0x50 => match insn.operands.first() {
                Some(Operand::Word(w)) => Fast::PushNum(*w as u16 as f32),
                _ => Fast::Generic,
            },
            0x0f | 0xf8 => match tgt(insn) {
                Some(t) if (t as usize) <= at => Fast::JmpBack(t),
                Some(t) => Fast::Jmp(t),
                None => Fast::Generic,
            },
            0x10 | 0xf9 => tgt(insn).map_or(Fast::Generic, Fast::Jnz),
            0x11 | 0xfa => tgt(insn).map_or(Fast::Generic, Fast::Jz),
            0x0d => Fast::Test,
            0x60 => match insn.operands.first() {
                Some(Operand::Value(v)) => match v.constant {
                    rustydream_image::Const::Null => Fast::PushNull,
                    rustydream_image::Const::Number(bits) => Fast::PushNum(f32::from_bits(bits)),
                    rustydream_image::Const::Str(s) => Fast::PushStr(s),
                    _ => Fast::Generic,
                },
                _ => Fast::Generic,
            },
            0x0e => Fast::Not,
            0x9e => Fast::IsNull,
            0xb2 => tgt(insn).map_or(Fast::Generic, Fast::JmpOr),
            0xb3 => tgt(insn).map_or(Fast::Generic, Fast::JmpAnd),
            0x12 => Fast::Ret,
            0x00 => Fast::End,
            0x51 => Fast::Pop,
            0xfb => match insn.operands.first() {
                Some(Operand::Word(n)) => Fast::PopN(*n),
                _ => Fast::Generic,
            },
            0x37 | 0x71 => Fast::Teq,
            0x38 => Fast::Tne,
            0x39..=0x3c => Fast::Cmp(insn.opcode as u16),
            0x3e..=0x41 => Fast::Arith(insn.opcode as u16),
            0x62..=0x67 => local_operand(insn, 0).map_or(Fast::Generic, |local| Fast::IncLocal { local, op: insn.opcode as u16 }),
            0x45 | 0x46 => local_operand(insn, 0).map_or(Fast::Generic, |local| Fast::AugLocal { local, op: insn.opcode as u16 }),
            0xfc => Fast::Check2,
            0xfd => match (tgt(insn), local_operand(insn, 1)) {
                (Some(exit), Some(local)) => Fast::ForRangeLocal { exit, local },
                _ => Fast::Generic,
            },
            0x30 => match (insn.operands.first(), insn.operands.get(1)) {
                (Some(Operand::Word(n)), Some(Operand::Proc(p))) if *n != 0xffff => Fast::CallGlob { proc: p.0, n: *n },
                (Some(Operand::Word(n)), Some(Operand::Word(p))) if *n != 0xffff => Fast::CallGlob { proc: *p, n: *n },
                _ => Fast::Generic,
            },
            _ => Fast::Generic,
        }
    }

    /// Run one decoded instruction. `insn` is the original instruction (what `exec` runs for [`Fast::Generic`] and for the
    /// cases a specialised form leaves to it); the frame's pc already points past it.
    #[inline(always)]
    pub(crate) fn step<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, insn: &Insn, fast: Fast) -> Flow {
        macro_rules! tr {
            ($e:expr) => {
                match $e {
                    Ok(v) => v,
                    Err(t) => return Flow::Out(Err(t)),
                }
            };
        }
        macro_rules! out {
            ($e:expr) => {
                return match $e {
                    Ok(Step::Next) => Flow::Same,
                    other => Flow::Out(other),
                }
            };
        }
        match fast {
            Fast::Generic => {
                crate::vm::CURRENT_OP.store(insn.opcode, std::sync::atomic::Ordering::Relaxed);
                Flow::Out(self.exec(host, fib, insn))
            }
            Fast::Nop => Flow::Same,
            Fast::GetLocal(i) => {
                let v = Vm::frame(fib).locals.get(i as usize).cloned().unwrap_or(Value::Null);
                let v = Vm::live(host, v);
                fib.stack.push(v);
                Flow::Same
            }
            Fast::GetArg(i) => {
                let v = Vm::frame(fib).args.get(i as usize).cloned().unwrap_or(Value::Null);
                let v = Vm::live(host, v);
                fib.stack.push(v);
                Flow::Same
            }
            Fast::GetDot => {
                let v = Vm::live(host, Vm::frame(fib).dot.clone());
                fib.stack.push(v);
                Flow::Same
            }
            Fast::GetSrc => {
                let v = Vm::live(host, Vm::frame(fib).src.clone());
                fib.stack.push(v);
                Flow::Same
            }
            Fast::GetGlobal(g) => {
                let v = Vm::live(host, self.globals.get(g as usize).cloned().unwrap_or(Value::Null));
                fib.stack.push(v);
                Flow::Same
            }
            Fast::SetLocal(i) => {
                let v = tr!(Vm::pop(fib));
                let f = Vm::frame(fib);
                let i = i as usize;
                if i >= f.locals.len() {
                    f.locals.resize(i + 1, Value::Null);
                }
                f.locals[i] = v;
                Flow::Same
            }
            Fast::SetArg(i) => {
                let v = tr!(Vm::pop(fib));
                let f = Vm::frame(fib);
                let i = i as usize;
                if i >= f.args.len() {
                    f.args.resize(i + 1, Value::Null);
                }
                f.args[i] = v;
                Flow::Same
            }
            Fast::SetDot => {
                let v = tr!(Vm::pop(fib));
                Vm::frame(fib).dot = v;
                Flow::Same
            }
            Fast::SetGlobal(g) => {
                let v = tr!(Vm::pop(fib));
                let i = g as usize;
                if i >= self.globals.len() {
                    self.globals.resize(i + 1, Value::Null);
                }
                self.globals_gen += 1;
                self.globals[i] = v;
                Flow::Same
            }
            Fast::GetLocalField { local, name, site } => {
                let f = Vm::frame(fib);
                let recv = Vm::live(host, f.locals.get(local as usize).cloned().unwrap_or(Value::Null));
                out!(self.fast_get_field(host, fib, recv, name, site, true))
            }
            Fast::GetArgField { arg, name, site } => {
                let f = Vm::frame(fib);
                let recv = Vm::live(host, f.args.get(arg as usize).cloned().unwrap_or(Value::Null));
                out!(self.fast_get_field(host, fib, recv, name, site, true))
            }
            Fast::GetSrcField { name, site } => {
                let recv = Vm::live(host, Vm::frame(fib).src.clone());
                out!(self.fast_get_field(host, fib, recv, name, site, true))
            }
            Fast::GetCacheField { name, site } => {
                let recv = Vm::frame(fib).cache.clone();
                out!(self.fast_get_field(host, fib, recv, name, site, false))
            }
            Fast::SetLocalField { local, name, site } => {
                let v = tr!(Vm::pop(fib));
                let f = Vm::frame(fib);
                let recv = Vm::live(host, f.locals.get(local as usize).cloned().unwrap_or(Value::Null));
                out!(self.fast_set_field(host, fib, recv, name, site, true, v, insn))
            }
            Fast::SetSrcField { name, site } => {
                let v = tr!(Vm::pop(fib));
                let recv = Vm::live(host, Vm::frame(fib).src.clone());
                out!(self.fast_set_field(host, fib, recv, name, site, true, v, insn))
            }
            Fast::SetCacheField { name, site } => {
                let v = tr!(Vm::pop(fib));
                let recv = Vm::frame(fib).cache.clone();
                out!(self.fast_set_field(host, fib, recv, name, site, false, v, insn))
            }
            Fast::PushNum(n) => {
                fib.stack.push(Value::Num(n));
                Flow::Same
            }
            Fast::Jmp(t) => {
                Vm::frame(fib).pc = t as usize;
                Flow::Same
            }
            Fast::JmpBack(t) => {
                Vm::frame(fib).pc = t as usize;
                Flow::Back
            }
            Fast::Jnz(t) => {
                let f = Vm::frame(fib);
                if f.flag {
                    let back = (t as usize) < f.pc;
                    f.pc = t as usize;
                    if back {
                        return Flow::Back;
                    }
                }
                Flow::Same
            }
            Fast::Jz(t) => {
                let f = Vm::frame(fib);
                if !f.flag {
                    let back = (t as usize) < f.pc;
                    f.pc = t as usize;
                    if back {
                        return Flow::Back;
                    }
                }
                Flow::Same
            }
            Fast::Test => {
                let v = tr!(Vm::pop(fib));
                Vm::frame(fib).flag = v.truthy();
                Flow::Same
            }
            Fast::PushNull => {
                fib.stack.push(Value::Null);
                Flow::Same
            }
            Fast::PushStr(s) => {
                let t = self.str_value(s);
                fib.stack.push(Value::Str(t));
                Flow::Same
            }
            Fast::Not => {
                let v = tr!(Vm::pop(fib));
                fib.stack.push(Value::bool(!v.truthy()));
                Flow::Same
            }
            Fast::IsNull => {
                let v = tr!(Vm::pop(fib));
                fib.stack.push(Value::bool(v.is_null()));
                Flow::Same
            }
            Fast::JmpOr(t) => {
                if tr!(Vm::peek_ref(fib)).truthy() {
                    Vm::frame(fib).pc = t as usize;
                } else {
                    fib.stack.pop();
                }
                Flow::Same
            }
            Fast::JmpAnd(t) => {
                if !tr!(Vm::peek_ref(fib)).truthy() {
                    Vm::frame(fib).pc = t as usize;
                } else {
                    fib.stack.pop();
                }
                Flow::Same
            }
            Fast::Ret => {
                let v = tr!(Vm::pop(fib));
                Flow::Out(self.do_return(fib, Some(v)))
            }
            Fast::End => Flow::Out(self.do_return(fib, None)),
            Fast::Pop => {
                tr!(Vm::pop(fib));
                Flow::Same
            }
            Fast::PopN(n) => {
                let base = Vm::frame(fib).base;
                let n = n as usize;
                if fib.stack.len() < base + n {
                    return Flow::Out(Err(Trap::Runtime("value stack underflow".into())));
                }
                let keep = fib.stack.len() - n;
                fib.stack.truncate(keep);
                Flow::Same
            }
            Fast::Teq => {
                let b = tr!(Vm::pop(fib));
                let eq = tr!(Vm::peek_ref(fib)).dm_eq(&b);
                Vm::frame(fib).flag = eq;
                Flow::Same
            }
            Fast::Tne => {
                let b = tr!(Vm::pop(fib));
                let a = tr!(Vm::pop(fib));
                fib.stack.push(Value::bool(!a.dm_eq(&b)));
                Flow::Same
            }
            Fast::Cmp(op) => {
                let b = tr!(Vm::pop(fib));
                let a = tr!(Vm::pop(fib));
                let r = match (&a, &b) {
                    (Value::Num(x), Value::Num(y)) => match op {
                        0x39 => x < y,
                        0x3a => x > y,
                        0x3b => x <= y,
                        _ => x >= y,
                    },
                    _ => tr!(self.compare(host, op as u32, &a, &b)),
                };
                fib.stack.push(Value::bool(r));
                Flow::Same
            }
            Fast::Arith(op) => {
                let b = tr!(Vm::pop(fib));
                let a = tr!(Vm::pop(fib));
                let r = match (&a, &b) {
                    (Value::Num(x), Value::Num(y)) if op != 0x41 || *y != 0.0 => Value::Num(match op {
                        0x3e => x + y,
                        0x3f => x - y,
                        0x40 => x * y,
                        _ => x / y,
                    }),
                    _ => tr!(self.binary(host, op as u32, a, b)),
                };
                fib.stack.push(r);
                Flow::Same
            }
            Fast::IncLocal { local, op } => {
                let f = Vm::frame(fib);
                let Some(Value::Num(n)) = f.locals.get(local as usize) else { return self.generic(host, fib, insn) };
                let n = *n;
                let new = if matches!(op, 0x62 | 0x63 | 0x66) { n + 1.0 } else { n - 1.0 };
                f.locals[local as usize] = Value::Num(new);
                match op {
                    0x62 | 0x64 => fib.stack.push(Value::Num(new)),
                    0x63 | 0x65 => fib.stack.push(Value::Num(n)),
                    _ => {}
                }
                Flow::Same
            }
            Fast::AugLocal { local, op } => {
                let base = Vm::frame(fib).base;
                let rhs = match fib.stack.last() {
                    Some(Value::Num(r)) if fib.stack.len() > base => *r,
                    _ => return self.generic(host, fib, insn),
                };
                let f = Vm::frame(fib);
                let Some(Value::Num(old)) = f.locals.get(local as usize) else { return self.generic(host, fib, insn) };
                let new = if op == 0x45 { *old + rhs } else { *old - rhs };
                f.locals[local as usize] = Value::Num(new);
                f.eval = Value::Num(new);
                fib.stack.pop();
                Flow::Same
            }
            Fast::Check2 => {
                let len = fib.stack.len();
                if len < 2 {
                    return Flow::Out(Err(Trap::Runtime("stack underflow".into())));
                }
                if fib.stack[len - 2..].iter().any(|v| v.as_num().is_none()) {
                    return Flow::Out(Err(Trap::Runtime("Invalid range in for loop".into())));
                }
                Flow::Same
            }
            Fast::ForRangeLocal { exit, local } => {
                let len = fib.stack.len();
                let (cur, end) = match (len.checked_sub(2).map(|i| &fib.stack[i..]), ()) {
                    (Some([Value::Num(c), Value::Num(e)]), ()) => (*c, *e),
                    _ => return self.generic(host, fib, insn),
                };
                if cur <= end {
                    fib.stack[len - 2] = Value::Num(cur + 1.0);
                    let f = Vm::frame(fib);
                    let i = local as usize;
                    if i >= f.locals.len() {
                        f.locals.resize(i + 1, Value::Null);
                    }
                    f.locals[i] = Value::Num(cur);
                } else {
                    Vm::frame(fib).pc = exit as usize;
                }
                Flow::Same
            }
            Fast::CallGlob { proc, n } => {
                let args = tr!(self.pop_args_pooled(fib, n as usize));
                Flow::Out(self.enter(fib, ProcId(proc), Value::Null, crate::calls::CallArgs { pos: args, named: Vec::new() }, RetMode::Push).map(|()| Step::Next))
            }
        }
    }

    /// The instruction through `exec` (a specialised form met an operand it does not cover).
    #[inline(never)]
    fn generic<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, insn: &Insn) -> Flow {
        crate::vm::CURRENT_OP.store(insn.opcode, std::sync::atomic::Ordering::Relaxed);
        Flow::Out(self.exec(host, fib, insn))
    }

    /// `recv.name` pushed: `set_cache` makes `recv` the Cache register first (a `SetCache(x, Field)` operand does).
    #[inline(always)]
    fn fast_get_field<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, recv: Value, name: StrId, site: u32, set_cache: bool) -> Result<Step, Trap> {
        let v = match recv {
            Value::Obj(o) => {
                if set_cache {
                    Vm::frame(fib).cache = Value::Obj(o);
                }
                self.read_obj_field_site(host, o, name, site as usize)?
            }
            other => {
                let v = self.read_field(host, &other, name);
                if set_cache {
                    Vm::frame(fib).cache = other;
                }
                v?
            }
        };
        fib.stack.push(Vm::live(host, v));
        Ok(Step::Next)
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn fast_set_field<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, recv: Value, name: StrId, site: u32, set_cache: bool, v: Value, insn: &Insn) -> Result<Step, Trap> {
        if set_cache {
            Vm::frame(fib).cache = recv.clone();
        }
        match recv {
            Value::Obj(o) => {
                let Some(v) = self.write_obj_field_fast_at(host, o, site as usize, v) else { return Ok(Step::Next) };
                // The name path, exactly as `write_place` runs it for `Place::Field`.
                self.write_obj_field_slow(host, o, name, crate::fieldic::dense_key(site as usize), site as usize, v)?;
                Ok(Step::Next)
            }
            _ => {
                // Not an object: the generic path raises the error (`place`), with the receiver already in the register.
                let Some(Operand::Var(var)) = insn.operands.first() else { return Err(Trap::Runtime("bad SetVar operand".into())) };
                match var {
                    VarRef::SetCache(_, b) => self.write_var(host, fib, b, v)?,
                    other => self.write_var(host, fib, other, v)?,
                }
                Ok(Step::Next)
            }
        }
    }
}
