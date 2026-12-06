//! Arithmetic, comparison, bit and list operators with BYOND semantics.

use crate::host::Host;
use crate::list::DmList;
use crate::value::Value;
use crate::vm::{Trap, Vm};

pub const OP_ADD: u32 = 0x3e;
pub const OP_SUB: u32 = 0x3f;
pub const OP_MUL: u32 = 0x40;
pub const OP_DIV: u32 = 0x41;
pub const OP_MOD: u32 = 0x42;
pub const OP_BAND: u32 = 0x7e;
pub const OP_BOR: u32 = 0x7f;
pub const OP_BXOR: u32 = 0x80;
pub const OP_LSHIFT: u32 = 0x82;
pub const OP_RSHIFT: u32 = 0x83;
pub const OP_POW: u32 = 0x6a;
pub const OP_MODULO: u32 = 0x176;

/// BYOND's bitwise operators work on 24-bit integers.
const MASK24: i64 = 0xff_ffff;

fn to_int(n: f32) -> i64 {
    if n.is_nan() {
        0
    } else {
        n as i64
    }
}

/// The binary operator an augmented-assignment opcode applies.
pub fn aug_operator(op: u32) -> Option<u32> {
    Some(match op {
        0x45 => OP_ADD,
        0x46 => OP_SUB,
        0x47 => OP_MUL,
        0x48 => OP_DIV,
        0x49 => OP_MOD,
        0x4a => OP_BAND,
        0x4b => OP_BOR,
        0x4c => OP_BXOR,
        0x4d => OP_LSHIFT,
        0x4e => OP_RSHIFT,
        0x177 => OP_MODULO,
        _ => return None,
    })
}

impl Vm {
    /// `a <op> b` for the arithmetic and bit opcodes.
    pub(crate) fn binary<H: Host>(&mut self, host: &mut H, op: u32, a: Value, b: Value) -> Result<Value, Trap> {
        if matches!(a, Value::Obj(_)) || matches!(b, Value::Obj(_)) {
            return host.operator(op, &a, &b).map_err(Trap::Runtime);
        }
        match op {
            OP_ADD => self.add(host, a, b),
            OP_SUB => self.sub(host, a, b),
            OP_BOR | OP_BAND if matches!(a, Value::List(_)) => {
                let Value::List(l) = a else { unreachable!() };
                let mut out = host.lists().get(l).ok_or_else(|| Trap::Runtime("bad list".into()))?.clone();
                let rhs: Vec<Value> = match &b {
                    Value::List(r) => host.lists().get(*r).ok_or_else(|| Trap::Runtime("bad list".into()))?.items.clone(),
                    Value::Null => Vec::new(),
                    other => vec![other.clone()],
                };
                if op == OP_BOR {
                    for it in rhs {
                        if out.position(&it).is_none() {
                            out.push(it);
                        }
                    }
                } else {
                    let mut kept = crate::list::DmList::default();
                    for (i, it) in out.items.iter().enumerate() {
                        if rhs.iter().any(|r| r.dm_eq(it)) {
                            match &out.assoc {
                                Some(av) if !av[i].is_null() => kept.push_assoc(it.clone(), av[i].clone()),
                                _ => kept.push(it.clone()),
                            }
                        }
                    }
                    out = kept;
                }
                Ok(Value::List(host.lists().alloc(out)))
            }
            _ => {
                let (x, y) = match (a.as_num(), b.as_num()) {
                    (Some(x), Some(y)) => (x, y),
                    _ => {
                        return Err(Trap::Runtime(format!(
                            "Cannot apply operator to {} and {}",
                            a.kind_name(),
                            b.kind_name()
                        )))
                    }
                };
                Ok(Value::Num(match op {
                    OP_MUL => x * y,
                    OP_DIV => {
                        if y == 0.0 {
                            return Err(Trap::Runtime("Division by zero".into()));
                        }
                        x / y
                    }
                    OP_MOD => {
                        let (xi, yi) = (to_int(x), to_int(y));
                        if yi == 0 {
                            return Err(Trap::Runtime("Modulo by zero".into()));
                        }
                        (xi % yi) as f32
                    }
                    OP_MODULO => {
                        if y == 0.0 {
                            return Err(Trap::Runtime("Modulo by zero".into()));
                        }
                        x - y * (x / y).floor()
                    }
                    OP_POW => x.powf(y),
                    OP_BAND => (to_int(x) & to_int(y) & MASK24) as f32,
                    OP_BOR => ((to_int(x) | to_int(y)) & MASK24) as f32,
                    OP_BXOR => ((to_int(x) ^ to_int(y)) & MASK24) as f32,
                    OP_LSHIFT => {
                        let s = to_int(y);
                        if !(0..64).contains(&s) {
                            0.0
                        } else {
                            ((to_int(x) << s) & MASK24) as f32
                        }
                    }
                    OP_RSHIFT => {
                        let s = to_int(y);
                        if !(0..64).contains(&s) {
                            0.0
                        } else {
                            ((to_int(x) & MASK24) >> s) as f32
                        }
                    }
                    other => return Err(Trap::Unimplemented(other)),
                }))
            }
        }
    }

    fn add<H: Host>(&mut self, host: &mut H, a: Value, b: Value) -> Result<Value, Trap> {
        match (&a, &b) {
            (Value::Str(x), _) => {
                let mut out = x.to_vec();
                out.extend_from_slice(&self.to_text(host, &b));
                Ok(Value::bytes(&out))
            }
            (Value::Null, Value::Str(_)) => Ok(b),
            (Value::Null, Value::List(_)) => {
                let empty = Value::List(host.lists().alloc(Default::default()));
                self.add(host, empty, b)
            }
            (Value::List(l), _) => {
                let mut items = host.lists().get(*l).ok_or_else(|| Trap::Runtime("bad list".into()))?.clone();
                match &b {
                    Value::List(r) => {
                        let rl = host.lists().get(*r).ok_or_else(|| Trap::Runtime("bad list".into()))?.clone();
                        for (i, it) in rl.items.iter().enumerate() {
                            match &rl.assoc {
                                Some(av) if !av[i].is_null() => items.push_assoc(it.clone(), av[i].clone()),
                                _ => items.push(it.clone()),
                            }
                        }
                    }
                    Value::Null => {}
                    other => items.push(other.clone()),
                }
                Ok(Value::List(host.lists().alloc(items)))
            }
            (Value::Num(_) | Value::Null, Value::Num(_) | Value::Null) => {
                Ok(Value::Num(a.as_num().unwrap() + b.as_num().unwrap()))
            }
            _ => Err(Trap::Runtime(format!("Cannot add {} and {}", a.kind_name(), b.kind_name()))),
        }
    }

    fn sub<H: Host>(&mut self, host: &mut H, a: Value, b: Value) -> Result<Value, Trap> {
        match (&a, &b) {
            (Value::List(l), _) => {
                let mut items: DmList = host.lists().get(*l).ok_or_else(|| Trap::Runtime("bad list".into()))?.clone();
                match &b {
                    Value::List(r) => {
                        let rl = host.lists().get(*r).ok_or_else(|| Trap::Runtime("bad list".into()))?.items.clone();
                        for v in rl {
                            items.remove_value(&v);
                        }
                    }
                    other => {
                        items.remove_value(other);
                    }
                }
                Ok(Value::List(host.lists().alloc(items)))
            }
            (Value::Num(_) | Value::Null, Value::Num(_) | Value::Null) => {
                Ok(Value::Num(a.as_num().unwrap() - b.as_num().unwrap()))
            }
            _ => Err(Trap::Runtime(format!("Cannot subtract {} from {}", b.kind_name(), a.kind_name()))),
        }
    }

    /// `<`, `>`, `<=`, `>=` (opcodes 0x39, 0x3a, 0x3b, 0x3c).
    pub(crate) fn compare<H: Host>(&mut self, host: &mut H, op: u32, a: &Value, b: &Value) -> Result<bool, Trap> {
        if matches!(a, Value::Obj(_)) || matches!(b, Value::Obj(_)) {
            return host.operator(op, a, b).map(|v| v.truthy()).map_err(Trap::Runtime);
        }
        let ord = match (a, b) {
            (Value::Str(x), Value::Str(y)) => x.to_ascii_lowercase().cmp(&y.to_ascii_lowercase()),
            _ => match (a.as_num(), b.as_num()) {
                (Some(x), Some(y)) => match x.partial_cmp(&y) {
                    Some(o) => o,
                    None => return Ok(false),
                },
                _ => {
                    return Err(Trap::Runtime(format!(
                        "Cannot compare {} and {}",
                        a.kind_name(),
                        b.kind_name()
                    )))
                }
            },
        };
        use std::cmp::Ordering::*;
        Ok(match op {
            0x39 => ord == Less,
            0x3a => ord == Greater,
            0x3b => ord != Greater,
            _ => ord != Less,
        })
    }

    /// Augmented assignment of `rhs` to the current value `old`; lists are
    /// edited in place and returned unchanged.
    pub(crate) fn augment<H: Host>(&mut self, host: &mut H, op: u32, old: Value, rhs: Value) -> Result<Value, Trap> {
        let binop = aug_operator(op).ok_or(Trap::Unimplemented(op))?;
        if let Value::List(l) = old {
            let rhs_items: Vec<Value> = match &rhs {
                Value::List(r) => host.lists().get(*r).map(|x| x.items.clone()).unwrap_or_default(),
                Value::Null => Vec::new(),
                other => vec![other.clone()],
            };
            let store = host.lists();
            let Some(list) = store.get_mut(l) else { return Err(Trap::Runtime("bad list".into())) };
            match binop {
                OP_ADD => {
                    for v in rhs_items {
                        list.push(v);
                    }
                }
                OP_SUB => {
                    for v in rhs_items {
                        list.remove_value(&v);
                    }
                }
                OP_BOR => {
                    for v in rhs_items {
                        if list.position(&v).is_none() {
                            list.push(v);
                        }
                    }
                }
                OP_BAND => {
                    let keep: Vec<Value> = list.items.iter().filter(|i| rhs_items.iter().any(|r| r.dm_eq(i))).cloned().collect();
                    list.items = keep;
                    list.assoc = None;
                }
                OP_BXOR => {
                    for v in rhs_items {
                        if !list.remove_value(&v) {
                            list.push(v);
                        }
                    }
                }
                _ => return Err(Trap::Runtime("Invalid list operation".into())),
            }
            return Ok(Value::List(l));
        }
        self.binary(host, binop, old, rhs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bit_ops_are_24_bit() {
        assert_eq!(to_int(-1.0) & MASK24, 0xff_ffff);
    }

    #[test]
    fn aug_operator_map() {
        assert_eq!(aug_operator(0x45), Some(OP_ADD));
        assert_eq!(aug_operator(0x177), Some(OP_MODULO));
        assert_eq!(aug_operator(0x3e), None);
    }
}
