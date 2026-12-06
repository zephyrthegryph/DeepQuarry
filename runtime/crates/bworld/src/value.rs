//! Run-time values of the BYOND path.

use rustydream_image::{Const, ProcId, ResId, StrId, TypeId};

/// An object (datum, atom, turf, area, mob) in the world store.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ObjId(pub u32);

/// A list in the world store.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ListId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value {
    Null,
    /// BYOND numbers are 32-bit floats.
    Num(f32),
    Str(StrId),
    Obj(ObjId),
    List(ListId),
    /// A type path as a value.
    Type(TypeId),
    /// A native primitive type (`/list` 40, `/savefile` 36, `/file` 39, `/client` 59).
    Primitive(u8),
    Proc(ProcId),
    Res(ResId),
    /// The global `vars` list.
    GlobalVars,
}

impl Value {
    pub fn num(n: f32) -> Self {
        Value::Num(n)
    }

    pub fn truthy(&self) -> bool {
        match self {
            Value::Null => false,
            Value::Num(n) => *n != 0.0,
            _ => true,
        }
    }

    /// The value a constant stands for. `Hidden` and `Instance` constants need
    /// the world (an initializer proc, a placement), so they return `None`.
    pub fn from_const(c: &Const) -> Option<Value> {
        Some(match *c {
            Const::Null => Value::Null,
            Const::Number(bits) => Value::Num(f32::from_bits(bits)),
            Const::Str(s) => Value::Str(s),
            Const::Resource(r) => Value::Res(r),
            Const::Type { ty, .. } => Value::Type(ty),
            Const::Primitive(tag) => Value::Primitive(tag),
            Const::Proc(p) => Value::Proc(p),
            Const::GlobalVars(_) => Value::GlobalVars,
            Const::Instance(_) | Const::Hidden(_) => return None,
        })
    }
}
