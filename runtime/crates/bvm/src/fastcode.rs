//! Pre-decoded instructions: the common opcodes resolved once per proc, at its first run.
//!
//! The image keeps BYOND's instructions (opcode + operand vector, variable operands as `VarRef` trees); executing one walks
//! the tree (`read_var` -> `read_var_raw` -> `SetCache` -> `Field`), builds a `Place` for a write and threads a `Result` through
//! each level. For the shapes that make up most of the executed instructions, [`Fast`] holds the resolved form: a local's
//! index, a field read's receiver and name and its own field-cache entry (a dense site, so it never collides), a jump's
//! target. Anything else is [`Fast::Generic`] and runs through `exec` unchanged, so behaviour is defined in one place: each
//! fast form does exactly what the generic path does for its shape (the conformance corpora and the boot's test match
//! check it), including the Cache register a `SetCache` leaves behind and the deleted-object read as null.
//!
//! Built per proc into [`Vm::fast`] the first time [`Vm::run`] enters the proc; `BVM_PROFILE` times fast and generic
//! instructions alike, by opcode.

use std::sync::Arc;

use rustydream_image::{Insn, Operand, ProcId, StrId, VarRef};

use crate::host::Host;
use crate::value::Value;
use crate::vm::{Fiber, Step, Trap, Vm};

#[derive(Clone, Copy, Debug)]
pub(crate) enum Fast {
    /// Run the instruction through `exec`.
    Generic,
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
    /// Jmp, Jnz, Jz (to a target in the proc).
    Jmp(u32),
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
        for insn in code.iter() {
            out.push(self.decode_fast(insn, code.len()));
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

    fn decode_fast(&mut self, insn: &Insn, len: usize) -> Fast {
        let tgt = |insn: &Insn| match insn.operands.first() {
            Some(Operand::Target(t)) if (*t as usize) <= len => Some(*t),
            _ => None,
        };
        match insn.opcode {
            0x33 | 0x34 => {
                let Some(Operand::Var(v)) = insn.operands.first() else { return Fast::Generic };
                let get = insn.opcode == 0x33;
                let field = match v {
                    VarRef::Local(l) => return if get { Fast::GetLocal(*l) } else { Fast::SetLocal(*l) },
                    VarRef::Arg(a) if get => return Fast::GetArg(*a),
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
            0x0f | 0xf8 => tgt(insn).map_or(Fast::Generic, Fast::Jmp),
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
            _ => Fast::Generic,
        }
    }

    /// Run one instruction: its fast form when it has one, else `exec`.
    #[inline(always)]
    pub(crate) fn exec_fast<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, insn: &Insn, fast: Fast) -> Result<Step, Trap> {
        match fast {
            Fast::Generic => self.exec(host, fib, insn),
            Fast::GetLocal(i) => {
                let v = Vm::frame(fib).locals.get(i as usize).cloned().unwrap_or(Value::Null);
                let v = Vm::live(host, v);
                fib.stack.push(v);
                Ok(Step::Next)
            }
            Fast::GetArg(i) => {
                let v = Vm::frame(fib).args.get(i as usize).cloned().unwrap_or(Value::Null);
                let v = Vm::live(host, v);
                fib.stack.push(v);
                Ok(Step::Next)
            }
            Fast::SetLocal(i) => {
                let v = Vm::pop(fib)?;
                let f = Vm::frame(fib);
                let i = i as usize;
                if i >= f.locals.len() {
                    f.locals.resize(i + 1, Value::Null);
                }
                f.locals[i] = v;
                Ok(Step::Next)
            }
            Fast::GetLocalField { local, name, site } => {
                let f = Vm::frame(fib);
                let recv = Vm::live(host, f.locals.get(local as usize).cloned().unwrap_or(Value::Null));
                self.fast_get_field(host, fib, recv, name, site, true)
            }
            Fast::GetArgField { arg, name, site } => {
                let f = Vm::frame(fib);
                let recv = Vm::live(host, f.args.get(arg as usize).cloned().unwrap_or(Value::Null));
                self.fast_get_field(host, fib, recv, name, site, true)
            }
            Fast::GetSrcField { name, site } => {
                let recv = Vm::live(host, Vm::frame(fib).src.clone());
                self.fast_get_field(host, fib, recv, name, site, true)
            }
            Fast::GetCacheField { name, site } => {
                let recv = Vm::frame(fib).cache.clone();
                self.fast_get_field(host, fib, recv, name, site, false)
            }
            Fast::SetLocalField { local, name, site } => {
                let v = Vm::pop(fib)?;
                let f = Vm::frame(fib);
                let recv = Vm::live(host, f.locals.get(local as usize).cloned().unwrap_or(Value::Null));
                self.fast_set_field(host, fib, recv, name, site, true, v, insn)
            }
            Fast::SetSrcField { name, site } => {
                let v = Vm::pop(fib)?;
                let recv = Vm::live(host, Vm::frame(fib).src.clone());
                self.fast_set_field(host, fib, recv, name, site, true, v, insn)
            }
            Fast::SetCacheField { name, site } => {
                let v = Vm::pop(fib)?;
                let recv = Vm::frame(fib).cache.clone();
                self.fast_set_field(host, fib, recv, name, site, false, v, insn)
            }
            Fast::PushNum(n) => {
                fib.stack.push(Value::Num(n));
                Ok(Step::Next)
            }
            Fast::Jmp(t) => {
                Vm::frame(fib).pc = t as usize;
                Ok(Step::Next)
            }
            Fast::Jnz(t) => {
                let f = Vm::frame(fib);
                if f.flag {
                    f.pc = t as usize;
                }
                Ok(Step::Next)
            }
            Fast::Jz(t) => {
                let f = Vm::frame(fib);
                if !f.flag {
                    f.pc = t as usize;
                }
                Ok(Step::Next)
            }
            Fast::Test => {
                let v = Vm::pop(fib)?;
                Vm::frame(fib).flag = v.truthy();
                Ok(Step::Next)
            }
            Fast::PushNull => {
                fib.stack.push(Value::Null);
                Ok(Step::Next)
            }
            Fast::PushStr(s) => {
                let t = self.str_value(s);
                fib.stack.push(Value::Str(t));
                Ok(Step::Next)
            }
            Fast::Not => {
                let v = Vm::pop(fib)?;
                fib.stack.push(Value::bool(!v.truthy()));
                Ok(Step::Next)
            }
            Fast::IsNull => {
                let v = Vm::pop(fib)?;
                fib.stack.push(Value::bool(v.is_null()));
                Ok(Step::Next)
            }
            Fast::JmpOr(t) => {
                if Vm::peek_ref(fib)?.truthy() {
                    Vm::frame(fib).pc = t as usize;
                } else {
                    fib.stack.pop();
                }
                Ok(Step::Next)
            }
            Fast::JmpAnd(t) => {
                if !Vm::peek_ref(fib)?.truthy() {
                    Vm::frame(fib).pc = t as usize;
                } else {
                    fib.stack.pop();
                }
                Ok(Step::Next)
            }
            Fast::Ret => {
                let v = Vm::pop(fib)?;
                self.do_return(fib, Some(v))
            }
            Fast::End => self.do_return(fib, None),
        }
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
