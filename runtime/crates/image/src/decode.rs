//! Bytecode decoding shared by both producers.
//!
//! `from_dmb` and `from_units` both end up holding a procedure as BYOND
//! instruction words in which every table-index operand is some producer
//! specific number. This module decodes those words into [`Insn`]s and asks a
//! [`Resolver`] what each number means, so both producers share one decoder and
//! cannot disagree about operand shapes, branch targets or value tags.

use std::collections::HashMap;

use byond_dmb::bytecode::{self, Operand as DOperand};
use byond_dmb::operands::{Value as DValue, ValueKind, Variable as DVariable};

use crate::code::*;
use crate::from_dmb::{ImageError, Res};
use crate::ids::*;
use crate::model::SourceLoc;

/// What a table-index number in decoded words means. A producer implements it
/// over its own numbering (the `.dmb` tables, or per-compile reference ids).
pub trait Resolver {
    fn s(&mut self, id: u32, what: &str) -> Res<StrId>;
    fn ty(&mut self, id: u32, what: &str) -> Res<TypeId>;
    /// A mob-path value (tag 8): the payload names a mob row; resolve to its class.
    fn mob_ty(&mut self, id: u32, what: &str) -> Res<TypeId>;
    fn res(&mut self, id: u32, what: &str) -> Res<ResId>;
    fn proc(&mut self, id: u32, what: &str) -> Res<ProcId>;
    fn inst(&mut self, id: u32, what: &str) -> Res<InstId>;
    fn global(&mut self, id: u32, what: &str) -> Res<GlobalId>;
    /// Called once per decoded instruction (the `.dmb` producer records opcode names).
    fn note_opcode(&mut self, _opcode: u32, _name: &'static str) {}
}

fn err<T>(message: impl Into<String>) -> Res<T> {
    Err(ImageError(message.into()))
}

/// A tagged constant.
pub fn const_of(r: &mut dyn Resolver, tag: u8, id: u32, number_bits: Option<u32>, what: &str) -> Res<Const> {
    use ValueKind as K;
    Ok(match K::from_tag(tag) {
        K::Null => Const::Null,
        K::Number => Const::Number(number_bits.unwrap_or(id)),
        K::String => Const::Str(r.s(id, what)?),
        K::Resource => Const::Resource(r.res(id, what)?),
        K::ProcPath => Const::Proc(r.proc(id, what)?),
        K::InstanceTypePath => Const::Instance(r.inst(id, what)?),
        K::HiddenInitializer => Const::Hidden(id),
        K::GlobalVars => Const::GlobalVars(id),
        K::MobPath => Const::Type { tag, ty: r.mob_ty(id, what)? },
        K::ClientPath | K::ListPath | K::FilePath | K::SavefilePath if id == 0 => Const::Primitive(tag),
        K::MovablePath
        | K::AtomPath
        | K::AreaPath
        | K::DatumPath
        | K::SavefilePath
        | K::FilePath
        | K::ListPath
        | K::ImagePath
        | K::ClientPath
        | K::BuiltinPath => Const::Type { tag, ty: r.ty(id, what)? },
        K::Other(t) => return err(format!("{what}: unknown value tag {t:#x} (payload {id:#x})")),
    })
}

pub fn value_of(r: &mut dyn Resolver, v: &DValue, what: &str) -> Res<Value> {
    let constant = const_of(r, v.tag(), v.id(), v.number_bits(), what)?;
    let tag_hi = (v.tag_word >> 16) as u16;
    let data_hi = if v.tag() == 0x2a { 0 } else { (v.data_word >> 16) as u16 };
    Ok(Value { constant, tag_hi, data_hi })
}

/// A constant in a record that has no room for the high wire bits.
pub fn plain_const(r: &mut dyn Resolver, v: &DValue, what: &str) -> Res<Const> {
    let value = value_of(r, v, what)?;
    if value.tag_hi != 0 || value.data_hi != 0 {
        return err(format!("{what}: value has high wire bits {:#x}/{:#x}", v.tag_word, v.data_word));
    }
    Ok(value.constant)
}

pub fn var_ref(r: &mut dyn Resolver, v: &DVariable, what: &str) -> Res<VarRef> {
    Ok(match v {
        DVariable::Field(id) => VarRef::Field(r.s(*id, what)?),
        DVariable::Usr => VarRef::Usr,
        DVariable::Src => VarRef::Src,
        DVariable::Args => VarRef::Args,
        DVariable::Dot => VarRef::Dot,
        DVariable::Cache => VarRef::Cache,
        DVariable::CacheKey => VarRef::CacheKey,
        DVariable::CacheIndex => VarRef::CacheIndex,
        DVariable::World => VarRef::World,
        DVariable::Caller => VarRef::Caller,
        DVariable::Callee => VarRef::Callee,
        DVariable::Null => VarRef::Null,
        DVariable::Arg(n) => VarRef::Arg(*n),
        DVariable::Local(n) => VarRef::Local(*n),
        DVariable::Global(id) => VarRef::Global(r.global(*id, what)?),
        DVariable::SetCache(a, b) => {
            VarRef::SetCache(Box::new(var_ref(r, a, what)?), Box::new(var_ref(r, b, what)?))
        }
        DVariable::Initial(x) => VarRef::Initial(Box::new(var_ref(r, x, what)?)),
        DVariable::IsSaved(x) => VarRef::IsSaved(Box::new(var_ref(r, x, what)?)),
        DVariable::DynamicProc(id) => VarRef::DynamicProc(r.s(*id, what)?),
        DVariable::DynamicVerb(id) => VarRef::DynamicVerb(r.s(*id, what)?),
        DVariable::StaticProc(id) => VarRef::StaticProc(r.proc(*id, what)?),
        DVariable::StaticVerb(id) => VarRef::StaticVerb(r.proc(*id, what)?),
    })
}

/// Decode one procedure's words. Branch targets become instruction indices;
/// the first `DbgFile`/`DbgLine` pair becomes the procedure's source location.
pub fn decode_code(r: &mut dyn Resolver, words: &[u32], what: &str) -> Res<(Vec<Insn>, Option<SourceLoc>)> {
    let decoded = bytecode::decode(words)
        .map_err(|e| ImageError(format!("{what}: decode error at word {}: {}", e.offset, e.reason)))?;
    let mut index_of: HashMap<usize, u32> = HashMap::with_capacity(decoded.len() + 1);
    for (i, ins) in decoded.iter().enumerate() {
        index_of.insert(ins.offset, i as u32);
    }
    index_of.insert(words.len(), decoded.len() as u32);
    let target = |word: u32, ins: &bytecode::Instruction| -> Res<u32> {
        match index_of.get(&(word as usize)) {
            Some(&i) => Ok(i),
            None => err(format!(
                "{what}: opcode {:#x} {} at word {}: branch target {word} is not an instruction boundary",
                ins.opcode, ins.name, ins.offset
            )),
        }
    };

    let mut out = Vec::with_capacity(decoded.len());
    let mut file: Option<StrId> = None;
    let mut source: Option<SourceLoc> = None;
    for ins in &decoded {
        r.note_opcode(ins.opcode, ins.name);
        let ctx = format!("{what}: opcode {:#x} {} at word {}", ins.opcode, ins.name, ins.offset);
        let typed = ins.typed_operands().map_err(|e| ImageError(format!("{ctx}: {}", e.reason)))?;
        let mut operands = Vec::with_capacity(typed.len());
        for (i, op) in typed.iter().enumerate() {
            operands.push(match op {
                DOperand::Word(w) => {
                    if i == 0 && bytecode::is_branch_opcode(ins.opcode) {
                        Operand::Target(target(*w, ins)?)
                    } else if i == 0 && matches!(ins.opcode, 0x02 | 0x04 | 0x84) {
                        Operand::Str(r.s(*w, &ctx)?)
                    } else if (ins.opcode == 0x30 && i == 1) || (ins.opcode == 0xcd && i == 0) {
                        Operand::Proc(r.proc(*w, &ctx)?)
                    } else {
                        Operand::Word(*w)
                    }
                }
                DOperand::Value(v) => Operand::Value(value_of(r, v, &ctx)?),
                DOperand::Variable(v) => Operand::Var(var_ref(r, v, &ctx)?),
                DOperand::Switch { cases, default } => {
                    let mut out_cases = Vec::with_capacity(cases.len());
                    for (v, t) in cases {
                        out_cases.push((value_of(r, v, &ctx)?, target(*t, ins)?));
                    }
                    Operand::Switch { cases: out_cases, default: target(*default, ins)? }
                }
                DOperand::PickSwitch { cases, default } => {
                    let mut out_cases = Vec::with_capacity(cases.len());
                    for (p, t) in cases {
                        out_cases.push((*p, target(*t, ins)?));
                    }
                    Operand::PickSwitch { cases: out_cases, default: target(*default, ins)? }
                }
                DOperand::RangeSwitch { ranges, exact, default } => {
                    let mut rg = Vec::with_capacity(ranges.len());
                    for (a, b, t) in ranges {
                        rg.push((value_of(r, a, &ctx)?, value_of(r, b, &ctx)?, target(*t, ins)?));
                    }
                    let mut e = Vec::with_capacity(exact.len());
                    for (v, t) in exact {
                        e.push((value_of(r, v, &ctx)?, target(*t, ins)?));
                    }
                    Operand::RangeSwitch { ranges: rg, exact: e, default: target(*default, ins)? }
                }
                DOperand::PickProb(ts) => {
                    let mut v = Vec::with_capacity(ts.len());
                    for t in ts {
                        v.push(target(*t, ins)?);
                    }
                    Operand::PickProb(v)
                }
            });
        }
        if source.is_none() {
            match (ins.opcode, operands.first()) {
                (0x84, Some(Operand::Str(s))) => file = Some(*s),
                (0x85, Some(Operand::Word(line))) => {
                    if let Some(file) = file {
                        source = Some(SourceLoc { file, line: *line });
                    }
                }
                _ => {}
            }
        }
        out.push(Insn { opcode: ins.opcode, operands });
    }
    Ok((out, source))
}
