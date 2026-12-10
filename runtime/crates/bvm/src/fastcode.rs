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

/// A number as BYOND's bit operators take it (`arith::to_int`): NaN is 0.
#[inline(always)]
fn int24(n: f32) -> i64 {
    if n.is_nan() {
        0
    } else {
        n as i64
    }
}

/// How the interpreter loop continues after one decoded instruction. Public for generated code (`crate::aot`).
#[doc(hidden)]
pub enum Flow {
    /// The same frame, the next instruction.
    Same,
    /// A loop back-edge was taken: the loop charges its budget here.
    Back,
    /// The frame may have changed (a call, a return, an `exec`d instruction), or the fiber stops: `Ok(Step::Next)` carries on.
    Out(Result<Step, Trap>),
}

/// Public for generated code (`crate::aot`), which reads the operands that name image ids from the decoded form.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub enum Fast {
    /// Run the instruction through `exec`.
    Generic,
    /// `new T` with no arguments (opcode 0x01, count 0): the type is popped and made without `exec`'s dispatch or an argument
    /// vector ([`Vm::new_value`]).
    NewNoArgs,
    /// DbgFile: no effect.
    Nop,
    /// DbgLine: a statement begins. The expression registers of the last one are let go ([`Vm::statement_boundary`]).
    Line,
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
    /// GetFlag (0x36): push the test flag as a number (aot-8: decoded so a body reads it in place, not through `exec`).
    GetFlag,
    /// PushCache (0x142) / PopCache (0x143): save the Cache register on the frame's save stack, restore it (aot-8).
    PushCache,
    PopCache,
    /// SetCacheJmpIfNull (0x13d, `keep`: a null stays pushed) and its no-push form (0x13e): pop into the Cache register, jump
    /// to `t` when it was null (aot-8).
    SetCacheJz { t: u32, keep: bool },
    /// IsText (0xa0): pop, push whether it is a text (aot-8).
    IsText,
    /// PushVal (0x60) of a constant that is not null, a number or a text (a type path, a resource, ...): `img_value` (aot-8).
    PushConst,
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
    /// Add, Sub, Mul, Div, Band, Bor, Bxor (the opcode): numbers here, anything else through `binary`.
    Arith(u16),
    /// ListGet / ListSet of a plain list by a number; anything else through `exec`.
    ListGet,
    ListSet,
    /// IsType.
    IsType,
    /// Call / CallStatement of a proc on a receiver in a local (`recv` 0), an argument (1) or `src` (2), with a plain argument
    /// count: the proc the receiver's type runs is cached at `site` ([`Vm::call_ic`]); a receiver that is no object, a cache
    /// miss with no proc, or a world proc runs through `exec`.
    CallMethod { recv: u8, n: u16, idx: u32, site: u32 },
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
    /// `src.vars[k]` with `k` a local (`arg` false) or an argument: `GetVar SetCache(Src, Field(vars))`, `GetVar k`, `ListGet`
    /// fused (the generated `get_var_by_name()`, runtime/docs/typed_contracts.md section 7): an object's variable read by its
    /// name without making the `vars` list, then on at `next`. Anything else (`src` not an object, a key not text) runs the first
    /// instruction as [`Fast::GetSrcField`] and the other two as decoded.
    SrcVarsGet { arg: bool, idx: u32, name: StrId, site: u32, next: u32 },
}

/// Where a fast field access receives its object.
enum Recv {
    Local(u32),
    Arg(u32),
    Src,
    Cache,
}

/// `?` for a [`Flow`]-returning op: an error ends the instruction as `Flow::Out(Err(..))`.
macro_rules! tr {
    ($e:expr) => {
        match $e {
            Ok(v) => v,
            Err(t) => return Flow::Out(Err(t)),
        }
    };
}

/// The op's result as a [`Flow`]: `Ok(Step::Next)` carries on in the same frame.
macro_rules! out {
    ($e:expr) => {
        return match $e {
            Ok(Step::Next) => Flow::Same,
            other => Flow::Out(other),
        }
    };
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
        // `src.vars[k]`: three instructions read as one (`Fast::SrcVarsGet`); the second and third keep their own forms, so a
        // jump to either still runs them.
        let vars_name = self.find_str(b"vars");
        for at in 0..code.len().saturating_sub(2) {
            let Fast::GetSrcField { name, site } = out[at] else { continue };
            if Some(name) != vars_name || code[at + 2].opcode != 0x7b {
                continue;
            }
            let key = match (code[at + 1].opcode, code[at + 1].operands.first()) {
                (0x33, Some(Operand::Var(VarRef::Arg(a)))) => (true, *a),
                (0x33, Some(Operand::Var(VarRef::Local(l)))) => (false, *l),
                _ => continue,
            };
            out[at] = Fast::SrcVarsGet { arg: key.0, idx: key.1, name, site, next: at as u32 + 3 };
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
            0x84 => Fast::Nop,
            0x85 => Fast::Line,
            0x01 if matches!(insn.operands.first(), Some(Operand::Word(0))) => Fast::NewNoArgs,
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
                    _ => Fast::PushConst,
                },
                _ => Fast::Generic,
            },
            0x0e => Fast::Not,
            0x9e => Fast::IsNull,
            0x36 => Fast::GetFlag,
            0x142 => Fast::PushCache,
            0x143 => Fast::PopCache,
            0x13d | 0x13e => tgt(insn).map_or(Fast::Generic, |t| Fast::SetCacheJz { t, keep: insn.opcode == 0x13d }),
            0xa0 => Fast::IsText,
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
            0x3e..=0x41 | 0x7e..=0x80 => Fast::Arith(insn.opcode as u16),
            0x7b => Fast::ListGet,
            0x7c => Fast::ListSet,
            0x7d => Fast::IsType,
            0x29 | 0x2a => {
                let (Some(Operand::Var(VarRef::SetCache(a, b))), Some(Operand::Word(n))) = (insn.operands.first(), insn.operands.get(1)) else { return Fast::Generic };
                if *n == 0xffff || *n > u16::MAX as u32 || !matches!(b.as_ref(), VarRef::StaticProc(_) | VarRef::DynamicProc(_)) {
                    return Fast::Generic;
                }
                let (recv, idx) = match a.as_ref() {
                    VarRef::Local(l) => (0u8, *l),
                    VarRef::Arg(x) => (1, *x),
                    VarRef::Src => (2, 0),
                    _ => return Fast::Generic,
                };
                let site = self.call_ic.len() as u32;
                self.call_ic.push((u32::MAX, 0));
                Fast::CallMethod { recv, n: *n as u16, idx, site }
            }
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
    /// cases a specialised form leaves to it); the frame's pc already points past it. Each arm is one `op_*` method: the
    /// interpreter dispatches here, generated code (`aot.rs`, `runtime/docs/aot.md`) calls the same methods directly, so an
    /// operation's behaviour is written once.
    #[inline(always)]
    pub(crate) fn step<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, insn: &Insn, fast: Fast) -> Flow {
        match fast {
            Fast::NewNoArgs => self.op_new_no_args(host, fib, insn),
            Fast::Generic => self.op_generic(host, fib, insn),
            Fast::Nop => Flow::Same,
            Fast::Line => self.op_line(host, fib),
            Fast::GetLocal(i) => self.op_get_local(host, fib, i),
            Fast::GetArg(i) => self.op_get_arg(host, fib, i),
            Fast::GetDot => self.op_get_dot(host, fib),
            Fast::GetSrc => self.op_get_src(host, fib),
            Fast::GetGlobal(g) => self.op_get_global(host, fib, g),
            Fast::SetLocal(i) => self.op_set_local(host, fib, i),
            Fast::SetArg(i) => self.op_set_arg(host, fib, i),
            Fast::SetDot => self.op_set_dot(host, fib),
            Fast::SetGlobal(g) => self.op_set_global(host, fib, g),
            Fast::GetLocalField { local, name, site } => self.op_get_local_field(host, fib, local, name, site),
            Fast::GetArgField { arg, name, site } => self.op_get_arg_field(host, fib, arg, name, site),
            Fast::GetSrcField { name, site } => self.op_get_src_field(host, fib, name, site),
            Fast::GetCacheField { name, site } => self.op_get_cache_field(host, fib, name, site),
            Fast::SetLocalField { local, name, site } => self.op_set_local_field(host, fib, insn, local, name, site),
            Fast::SetSrcField { name, site } => self.op_set_src_field(host, fib, insn, name, site),
            Fast::SetCacheField { name, site } => self.op_set_cache_field(host, fib, insn, name, site),
            Fast::PushNum(n) => Vm::op_push_num(fib, n),
            Fast::Jmp(t) => Vm::op_jmp(fib, t),
            Fast::JmpBack(t) => Vm::op_jmp_back(fib, t),
            Fast::Jnz(t) => Vm::op_jnz(fib, t),
            Fast::Jz(t) => Vm::op_jz(fib, t),
            Fast::Test => Vm::op_test(fib),
            Fast::PushNull => Vm::op_push_null(fib),
            Fast::PushStr(s) => self.op_push_str(fib, s),
            Fast::Not => Vm::op_not(fib),
            Fast::IsNull => Vm::op_is_null(fib),
            Fast::GetFlag => Vm::op_get_flag(fib),
            Fast::PushCache => self.op_push_cache(fib),
            Fast::PopCache => self.op_pop_cache(host, fib),
            Fast::SetCacheJz { t, keep } => self.op_set_cache_jz(host, fib, t, keep),
            Fast::IsText => Vm::op_is_text(fib),
            Fast::PushConst => self.op_push_const(fib, insn),
            Fast::JmpOr(t) => Vm::op_jmp_or(fib, t),
            Fast::JmpAnd(t) => Vm::op_jmp_and(fib, t),
            Fast::Ret => self.op_ret(host, fib),
            Fast::End => self.op_end(host, fib),
            Fast::Pop => self.op_pop(host, fib),
            Fast::PopN(n) => Vm::op_pop_n(fib, n),
            Fast::Teq => Vm::op_teq(fib),
            Fast::Tne => Vm::op_tne(fib),
            Fast::Cmp(op) => self.op_cmp(host, fib, op),
            Fast::Arith(op) => self.op_arith(host, fib, op),
            Fast::IncLocal { local, op } => self.op_inc_local(host, fib, insn, local, op),
            Fast::AugLocal { local, op } => self.op_aug_local(host, fib, insn, local, op),
            Fast::Check2 => Vm::op_check2(fib),
            Fast::ForRangeLocal { exit, local } => self.op_for_range_local(host, fib, insn, exit, local),
            Fast::ListGet => self.op_list_get(host, fib, insn),
            Fast::ListSet => self.op_list_set(host, fib, insn),
            Fast::IsType => self.op_is_type(host, fib),
            Fast::CallMethod { recv, n, idx, site } => self.op_call_method(host, fib, insn, recv, n, idx, site),
            Fast::CallGlob { proc, n } => self.op_call_glob(host, fib, proc, n),
            Fast::SrcVarsGet { arg, idx, name, site, next } => self.op_src_vars_get(host, fib, arg, idx, name, site, next),
        }
    }

    /// Any instruction through `exec`.
    #[doc(hidden)]
    #[inline(always)]
    pub fn op_new_no_args<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, insn: &Insn) -> Flow {
        crate::vm::CURRENT_OP.store(insn.opcode, std::sync::atomic::Ordering::Relaxed);
        let ty = tr!(Vm::pop(fib));
        let depth = fib.frames.len();
        match self.new_value(host, fib, ty, crate::calls::CallArgs::default()) {
            // `New()` or an initializer pushed a frame: the loop picks it up.
            Ok(()) if fib.frames.len() != depth => Flow::Out(Ok(Step::Next)),
            Ok(()) => Flow::Same,
            Err(t) => Flow::Out(Err(t)),
        }
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_generic<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, insn: &Insn) -> Flow {
        crate::vm::CURRENT_OP.store(insn.opcode, std::sync::atomic::Ordering::Relaxed);
        Flow::Out(self.exec(host, fib, insn))
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_line<H: Host>(&mut self, host: &mut H, fib: &mut Fiber) -> Flow {
        self.statement_boundary(host, fib);
        Flow::Same
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_get_local<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, i: u32) -> Flow {
        let v = Vm::frame(fib).locals.get(i as usize).cloned().unwrap_or(Value::Null);
        let v = Vm::live(host, v);
        fib.stack.push(v);
        Flow::Same
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_get_arg<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, i: u32) -> Flow {
        let v = Vm::frame(fib).args.get(i as usize).cloned().unwrap_or(Value::Null);
        let v = Vm::live(host, v);
        fib.stack.push(v);
        Flow::Same
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_get_dot<H: Host>(&mut self, host: &mut H, fib: &mut Fiber) -> Flow {
        let v = Vm::live(host, Vm::frame(fib).dot.clone());
        fib.stack.push(v);
        Flow::Same
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_get_src<H: Host>(&mut self, host: &mut H, fib: &mut Fiber) -> Flow {
        let v = Vm::live(host, Vm::frame(fib).src.clone());
        fib.stack.push(v);
        Flow::Same
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_get_global<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, g: u32) -> Flow {
        let v = Vm::live(host, self.globals.get(g as usize).cloned().unwrap_or(Value::Null));
        fib.stack.push(v);
        Flow::Same
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_set_local<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, i: u32) -> Flow {
        let v = tr!(Vm::pop(fib));
        let depth = fib.frames.len();
        let f = Vm::frame(fib);
        let i = i as usize;
        if i >= f.locals.len() {
            f.locals.resize(i + 1, Value::Null);
        }
        self.store_var(host, f, depth, false, i, v);
        Flow::Same
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_set_arg<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, i: u32) -> Flow {
        let v = tr!(Vm::pop(fib));
        let depth = fib.frames.len();
        let f = Vm::frame(fib);
        let i = i as usize;
        if i >= f.args.len() {
            f.args.resize(i + 1, Value::Null);
        }
        self.store_var(host, f, depth, true, i, v);
        Flow::Same
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_set_dot<H: Host>(&mut self, host: &mut H, fib: &mut Fiber) -> Flow {
        let v = tr!(Vm::pop(fib));
        self.store_frame_place(host, fib, crate::lifetime::FramePlace::Dot, v);
        Flow::Same
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_set_global<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, g: u32) -> Flow {
        let v = tr!(Vm::pop(fib));
        let i = g as usize;
        if i >= self.globals.len() {
            self.globals.resize(i + 1, Value::Null);
        }
        self.globals_gen += 1;
        infer_note!(host, crate::infercheck::Place::Global(i as u32), &v);
        Vm::store_counted(host, &mut self.globals[i], v);
        Flow::Same
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_get_local_field<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, local: u32, name: StrId, site: u32) -> Flow {
        let f = Vm::frame(fib);
        let recv = Vm::live(host, f.locals.get(local as usize).cloned().unwrap_or(Value::Null));
        out!(self.fast_get_field(host, fib, recv, name, site, true))
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_get_arg_field<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, arg: u32, name: StrId, site: u32) -> Flow {
        let f = Vm::frame(fib);
        let recv = Vm::live(host, f.args.get(arg as usize).cloned().unwrap_or(Value::Null));
        out!(self.fast_get_field(host, fib, recv, name, site, true))
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_get_src_field<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, name: StrId, site: u32) -> Flow {
        let recv = Vm::live(host, Vm::frame(fib).src.clone());
        out!(self.fast_get_field(host, fib, recv, name, site, true))
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_get_cache_field<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, name: StrId, site: u32) -> Flow {
        let recv = Vm::frame(fib).cache.clone();
        out!(self.fast_get_field(host, fib, recv, name, site, false))
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_set_local_field<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, insn: &Insn, local: u32, name: StrId, site: u32) -> Flow {
        let v = tr!(Vm::pop(fib));
        let f = Vm::frame(fib);
        let recv = Vm::live(host, f.locals.get(local as usize).cloned().unwrap_or(Value::Null));
        out!(self.fast_set_field(host, fib, recv, name, site, true, v, insn))
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_set_src_field<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, insn: &Insn, name: StrId, site: u32) -> Flow {
        let v = tr!(Vm::pop(fib));
        let recv = Vm::live(host, Vm::frame(fib).src.clone());
        out!(self.fast_set_field(host, fib, recv, name, site, true, v, insn))
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_set_cache_field<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, insn: &Insn, name: StrId, site: u32) -> Flow {
        let v = tr!(Vm::pop(fib));
        let recv = Vm::frame(fib).cache.clone();
        out!(self.fast_set_field(host, fib, recv, name, site, false, v, insn))
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_push_num(fib: &mut Fiber, n: f32) -> Flow {
        fib.stack.push(Value::Num(n));
        Flow::Same
    }

    /// [`Fast::SrcVarsGet`]: the Cache register is `src` afterwards, as the first instruction leaves it.
    #[doc(hidden)]
    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub fn op_src_vars_get<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, arg: bool, idx: u32, name: StrId, site: u32, next: u32) -> Flow {
        let f = Vm::frame(fib);
        let src = Vm::live(host, f.src.clone());
        let key = if arg { f.args.get(idx as usize) } else { f.locals.get(idx as usize) }.cloned().unwrap_or(Value::Null);
        if let Value::Obj(o) = src {
            if let Some(r) = self.vars_get_fused(host, o, &key) {
                self.set_cache(host, fib, Value::Obj(o));
                let v = tr!(r);
                let v = Vm::live(host, v);
                fib.stack.push(v);
                Vm::frame(fib).pc = next as usize;
                return Flow::Same;
            }
        }
        self.op_get_src_field(host, fib, name, site)
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_jmp(fib: &mut Fiber, t: u32) -> Flow {
        Vm::frame(fib).pc = t as usize;
        Flow::Same
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_jmp_back(fib: &mut Fiber, t: u32) -> Flow {
        Vm::frame(fib).pc = t as usize;
        Flow::Back
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_jnz(fib: &mut Fiber, t: u32) -> Flow {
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

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_jz(fib: &mut Fiber, t: u32) -> Flow {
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

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_test(fib: &mut Fiber) -> Flow {
        let v = tr!(Vm::pop(fib));
        Vm::frame(fib).flag = v.truthy();
        Flow::Same
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_push_null(fib: &mut Fiber) -> Flow {
        fib.stack.push(Value::Null);
        Flow::Same
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_push_str(&mut self, fib: &mut Fiber, s: StrId) -> Flow {
        let t = self.str_value(s);
        fib.stack.push(Value::Str(t));
        Flow::Same
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_not(fib: &mut Fiber) -> Flow {
        let v = tr!(Vm::pop(fib));
        fib.stack.push(Value::bool(!v.truthy()));
        Flow::Same
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_push_cache(&mut self, fib: &mut Fiber) -> Flow {
        self.push_cache(fib);
        Flow::Same
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_pop_cache<H: Host>(&mut self, host: &mut H, fib: &mut Fiber) -> Flow {
        match self.pop_cache(host, fib) {
            Ok(()) => Flow::Same,
            Err(t) => Flow::Out(Err(t)),
        }
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_set_cache_jz<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, t: u32, keep: bool) -> Flow {
        let v = tr!(Vm::pop(fib));
        if self.set_cache_null(host, fib, v, keep) {
            Vm::frame(fib).pc = t as usize;
        }
        Flow::Same
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_is_text(fib: &mut Fiber) -> Flow {
        let v = tr!(Vm::pop(fib));
        fib.stack.push(Value::bool(matches!(v, Value::Str(_))));
        Flow::Same
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_push_const(&mut self, fib: &mut Fiber, insn: &Insn) -> Flow {
        let v = self.const_operand(insn);
        fib.stack.push(v);
        Flow::Same
    }

    /// `PushCache`: the Cache register onto the frame's save stack.
    pub(crate) fn push_cache(&mut self, fib: &mut Fiber) {
        let f = Vm::frame(fib);
        let c = f.cache.clone();
        if f.cache_saved.capacity() == 0 {
            f.cache_saved = self.vec_pool.pop().unwrap_or_default();
        }
        f.cache_saved.push(c);
    }

    /// `PopCache`: the Cache register back from the save stack.
    pub(crate) fn pop_cache<H: Host>(&mut self, host: &mut H, fib: &mut Fiber) -> Result<(), Trap> {
        let v = Vm::frame(fib).cache_saved.pop().ok_or_else(|| Trap::Runtime("cache save stack underflow".into()))?;
        self.set_cache(host, fib, v);
        Ok(())
    }

    /// `SetCacheJmpIfNull`: `v` becomes the Cache register; `true` (the op jumps) when it is null, with a null pushed when `keep`.
    pub(crate) fn set_cache_null<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, v: Value, keep: bool) -> bool {
        let null = v.is_null();
        self.set_cache(host, fib, v);
        if null && keep {
            fib.stack.push(Value::Null);
        }
        null
    }

    /// The constant a `PushVal` pushes.
    pub(crate) fn const_operand(&mut self, insn: &Insn) -> Value {
        match insn.operands.first() {
            Some(Operand::Value(v)) => self.img_value(v),
            _ => Value::Null,
        }
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_get_flag(fib: &mut Fiber) -> Flow {
        let f = Vm::frame(fib).flag;
        fib.stack.push(Value::bool(f));
        Flow::Same
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_is_null(fib: &mut Fiber) -> Flow {
        let v = tr!(Vm::pop(fib));
        fib.stack.push(Value::bool(v.is_null()));
        Flow::Same
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_jmp_or(fib: &mut Fiber, t: u32) -> Flow {
        if tr!(Vm::peek_ref(fib)).truthy() {
            Vm::frame(fib).pc = t as usize;
        } else {
            fib.stack.pop();
        }
        Flow::Same
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_jmp_and(fib: &mut Fiber, t: u32) -> Flow {
        if !tr!(Vm::peek_ref(fib)).truthy() {
            Vm::frame(fib).pc = t as usize;
        } else {
            fib.stack.pop();
        }
        Flow::Same
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_ret<H: Host>(&mut self, host: &mut H, fib: &mut Fiber) -> Flow {
        let v = tr!(Vm::pop(fib));
        Flow::Out(self.do_return(host, fib, Some(v)))
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_end<H: Host>(&mut self, host: &mut H, fib: &mut Fiber) -> Flow {
        Flow::Out(self.do_return(host, fib, None))
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_pop<H: Host>(&mut self, host: &mut H, fib: &mut Fiber) -> Flow {
        // A discarded statement value (`new /x` alone, a call's unused result): what the reclaim kept for it is looked at again.
        let v = tr!(Vm::pop(fib));
        if matches!(v, Value::Obj(_) | Value::List(_)) {
            let frame = fib.frames.len().saturating_sub(1);
            self.let_go(host, &v, frame);
        }
        Flow::Same
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_pop_n(fib: &mut Fiber, n: u32) -> Flow {
        let base = Vm::frame(fib).base;
        let n = n as usize;
        if fib.stack.len() < base + n {
            return Flow::Out(Err(Trap::Runtime("value stack underflow".into())));
        }
        let keep = fib.stack.len() - n;
        fib.stack.truncate(keep);
        Flow::Same
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_teq(fib: &mut Fiber) -> Flow {
        let b = tr!(Vm::pop(fib));
        let eq = tr!(Vm::peek_ref(fib)).dm_eq(&b);
        Vm::frame(fib).flag = eq;
        Flow::Same
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_tne(fib: &mut Fiber) -> Flow {
        let b = tr!(Vm::pop(fib));
        let a = tr!(Vm::pop(fib));
        fib.stack.push(Value::bool(!a.dm_eq(&b)));
        Flow::Same
    }

    /// Tlt, Tgt, Tle, Tge (the opcode) of two numbers.
    #[doc(hidden)]
    #[inline(always)]
    pub fn cmp_num(op: u16, x: f32, y: f32) -> bool {
        match op {
            0x39 => x < y,
            0x3a => x > y,
            0x3b => x <= y,
            _ => x >= y,
        }
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_cmp<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, op: u16) -> Flow {
        let b = tr!(Vm::pop(fib));
        let a = tr!(Vm::pop(fib));
        let r = match (&a, &b) {
            (Value::Num(x), Value::Num(y)) => Vm::cmp_num(op, *x, *y),
            _ => tr!(self.compare(host, op as u32, &a, &b)),
        };
        fib.stack.push(Value::bool(r));
        Flow::Same
    }

    /// Add, Sub, Mul, Div, Band, Bor, Bxor (the opcode) of two numbers; `None` (left to `binary`) for a division by zero.
    #[doc(hidden)]
    #[inline(always)]
    pub fn arith_num(op: u16, x: f32, y: f32) -> Option<f32> {
        if op == 0x41 && y == 0.0 {
            return None;
        }
        Some(match op {
            0x3e => x + y,
            0x3f => x - y,
            0x40 => x * y,
            0x41 => x / y,
            // 24-bit integers, as `binary` computes them.
            0x7e => (int24(x) & int24(y) & 0xff_ffff) as f32,
            0x7f => ((int24(x) | int24(y)) & 0xff_ffff) as f32,
            _ => ((int24(x) ^ int24(y)) & 0xff_ffff) as f32,
        })
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_arith<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, op: u16) -> Flow {
        let b = tr!(Vm::pop(fib));
        let a = tr!(Vm::pop(fib));
        let r = match (&a, &b) {
            (Value::Num(x), Value::Num(y)) => match Vm::arith_num(op, *x, *y) {
                Some(r) => Value::Num(r),
                None => tr!(self.binary(host, op as u32, a, b)),
            },
            _ => tr!(self.binary(host, op as u32, a, b)),
        };
        fib.stack.push(r);
        Flow::Same
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_inc_local<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, insn: &Insn, local: u32, op: u16) -> Flow {
        let f = Vm::frame(fib);
        let Some(Value::Num(n)) = f.locals.get(local as usize) else { return self.generic(host, fib, insn) };
        let n = *n;
        let new = if matches!(op, 0x62 | 0x63 | 0x66) { n + 1.0 } else { n - 1.0 };
        f.locals[local as usize] = Value::Num(new);
        #[cfg(feature = "infer-check")]
        {
            let p = f.proc;
            crate::infercheck::note(host, crate::infercheck::Place::Local(p, local), &Value::Num(new));
        }
        match op {
            0x62 | 0x64 => fib.stack.push(Value::Num(new)),
            0x63 | 0x65 => fib.stack.push(Value::Num(n)),
            _ => {}
        }
        Flow::Same
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_aug_local<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, insn: &Insn, local: u32, op: u16) -> Flow {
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
        #[cfg(feature = "infer-check")]
        {
            let p = f.proc;
            crate::infercheck::note(host, crate::infercheck::Place::Local(p, local), &Value::Num(new));
        }
        fib.stack.pop();
        Flow::Same
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_check2(fib: &mut Fiber) -> Flow {
        let len = fib.stack.len();
        if len < 2 {
            return Flow::Out(Err(Trap::Runtime("stack underflow".into())));
        }
        if fib.stack[len - 2..].iter().any(|v| v.as_num().is_none()) {
            return Flow::Out(Err(Trap::Runtime("Invalid range in for loop".into())));
        }
        Flow::Same
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_for_range_local<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, insn: &Insn, exit: u32, local: u32) -> Flow {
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
            let old = std::mem::replace(&mut f.locals[i], Value::Num(cur));
            let top = fib.frames.len() - 1;
            self.let_go(host, &old, top);
        } else {
            Vm::frame(fib).pc = exit as usize;
        }
        Flow::Same
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_list_get<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, insn: &Insn) -> Flow {
        let len = fib.stack.len();
        if len >= Vm::frame(fib).base + 2 {
            if let [Value::List(l), Value::Num(n)] = &fib.stack[len - 2..] {
                let (l, i) = (*l, *n as i64);
                let item = match host.lists().get(l) {
                    Some(list) if list.vars_of.is_none() && !list.alist && i >= 1 => list.items.get(i as usize - 1).cloned(),
                    _ => None,
                };
                if let Some(v) = item {
                    fib.stack.truncate(len - 2);
                    let v = Vm::live(host, v);
                    fib.stack.push(v);
                    return Flow::Same;
                }
            }
        }
        self.generic(host, fib, insn)
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_list_set<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, insn: &Insn) -> Flow {
        let len = fib.stack.len();
        if len >= Vm::frame(fib).base + 3 {
            if let [Value::List(l), Value::Num(_)] = &fib.stack[len - 2..] {
                let l = *l;
                if host.lists().get(l).is_some_and(|list| list.vars_of.is_none()) {
                    let key = fib.stack.pop().unwrap_or(Value::Null);
                    fib.stack.pop();
                    let v = fib.stack.pop().unwrap_or(Value::Null);
                    tr!(host.lists().set_index(l, &key, v).map_err(Trap::Runtime));
                    return Flow::Same;
                }
            }
        }
        self.generic(host, fib, insn)
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_is_type<H: Host>(&mut self, host: &mut H, fib: &mut Fiber) -> Flow {
        let t = tr!(Vm::pop(fib));
        let v = tr!(Vm::pop(fib));
        let r = self.is_type(host, &v, &t);
        fib.stack.push(Value::bool(r));
        Flow::Same
    }

    #[doc(hidden)]
    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub fn op_call_method<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, insn: &Insn, recv: u8, n: u16, idx: u32, site: u32) -> Flow {
        let f = Vm::frame(fib);
        let r = match recv {
            0 => f.locals.get(idx as usize).cloned().unwrap_or(Value::Null),
            1 => f.args.get(idx as usize).cloned().unwrap_or(Value::Null),
            _ => f.src.clone(),
        };
        let Value::Obj(o) = Vm::live(host, r) else { return self.generic(host, fib, insn) };
        let Some(ty) = host.type_of(o) else { return self.generic(host, fib, insn) };
        let (cty, cproc) = self.call_ic[site as usize];
        let proc = if cty == ty.0 {
            ProcId(cproc)
        } else {
            match self.method_for(insn, ty) {
                Some(p) => {
                    self.call_ic[site as usize] = (ty.0, p.0);
                    p
                }
                None => return self.generic(host, fib, insn),
            }
        };
        // As `call_target` leaves it: the receiver in the Cache register.
        self.set_cache(host, fib, Value::Obj(o));
        let args = tr!(self.pop_args_pooled(fib, n as usize));
        Flow::Out(self.enter(host, fib, proc, Value::Obj(o), crate::calls::CallArgs { pos: args, named: Vec::new() }, RetMode::Push).map(|()| Step::Next))
    }

    #[doc(hidden)]
    #[inline(always)]
    pub fn op_call_glob<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, proc: u32, n: u32) -> Flow {
        let args = tr!(self.pop_args_pooled(fib, n as usize));
        Flow::Out(self.enter(host, fib, ProcId(proc), Value::Null, crate::calls::CallArgs { pos: args, named: Vec::new() }, RetMode::Push).map(|()| Step::Next))
    }

    /// The proc a decoded method call runs on a receiver of type `ty`, as `dispatch_call` finds it: the receiver type's own
    /// definition of the name, else the static proc the site names. `None` (left to `exec`) for a world proc or a name the type
    /// does not define.
    fn method_for(&mut self, insn: &Insn, ty: rustydream_image::TypeId) -> Option<ProcId> {
        let Some(Operand::Var(VarRef::SetCache(_, b))) = insn.operands.first() else { return None };
        match b.as_ref() {
            VarRef::StaticProc(p) => {
                let def = &self.image.procs[p.index()];
                if !matches!(def.owner, rustydream_image::ProcOwner::Type(_)) {
                    return None;
                }
                let name = def.name?;
                self.find_proc(ty, name).or(Some(*p))
            }
            VarRef::DynamicProc(s) => self.find_proc(ty, *s),
            _ => None,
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
                    self.set_cache(host, fib, Value::Obj(o));
                }
                self.read_obj_field_site(host, o, name, site as usize)?
            }
            other => {
                let v = self.read_field(host, &other, name);
                if set_cache {
                    self.set_cache(host, fib, other);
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
            self.set_cache(host, fib, recv.clone());
        }
        match recv {
            Value::Obj(o) => {
                infer_note!(host, crate::infercheck::Place::Field(host.type_of(o), name), &v);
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
