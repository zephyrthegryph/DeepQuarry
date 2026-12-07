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
    /// Calls the proc `name` (`operator+`, `Del`, ...) the object's type defines, to completion.
    /// `None` when `recv` is no object or its type defines no such proc.
    pub(crate) fn user_proc<H: Host>(&mut self, host: &mut H, recv: &Value, name: &[u8], args: Vec<Value>) -> Result<Option<Value>, Trap> {
        let Value::Obj(o) = recv else { return Ok(None) };
        let Some(ty) = host.type_of(*o) else { return Ok(None) };
        let Some(sid) = self.find_str(name) else { return Ok(None) };
        let Some(p) = self.find_proc(ty, sid) else { return Ok(None) };
        match self.call_sync(host, p, recv.clone(), args) {
            Ok(v) => Ok(Some(v)),
            Err(e) => Err(Trap::Runtime(e.message)),
        }
    }

    /// A value as DreamDaemon quotes it in an error message: text in quotes, numbers as printed.
    pub(crate) fn src_text<H: Host>(&mut self, host: &mut H, v: &Value) -> String {
        match v {
            Value::Str(s) => format!("\"{}\"", String::from_utf8_lossy(s)),
            Value::Null => "null".into(),
            Value::Obj(o) => {
                let t = String::from_utf8_lossy(&self.to_text(host, other_obj(v))).into_owned();
                let ty = host.type_of(*o).map(|t| String::from_utf8_lossy(self.image.string(self.image.types[t.index()].path)).into_owned()).unwrap_or_default();
                format!("{t} ({ty})")
            }
            other => String::from_utf8_lossy(&self.to_text(host, other)).into_owned(),
        }
    }

    /// The runtime error for `a <op> b` on operands that do not support it.
    pub(crate) fn op_error<H: Host>(&mut self, host: &mut H, op: u32, a: &Value, b: &Value, aug: bool) -> Trap {
        let (sym, mismatch) = match op {
            OP_ADD => ("+", true),
            OP_SUB => ("-", true),
            OP_MUL => ("*", false),
            OP_DIV => ("/", false),
            OP_MOD => ("%", false),
            OP_MODULO => ("%%", false),
            OP_POW => ("**", false),
            OP_BAND => ("&", true),
            OP_BOR => ("|", true),
            OP_BXOR => ("^", true),
            OP_LSHIFT => ("<<", true),
            OP_RSHIFT => (">>", true),
            _ => ("?", true),
        };
        let eq = if aug { "=" } else { "" };
        let (x, y) = (self.src_text(host, a), self.src_text(host, b));
        let what = if mismatch { "type mismatch" } else { "Undefined operation" };
        Trap::Runtime(format!("{what}: {x} {sym}{eq} {y}"))
    }

    /// `a <op> b` for the arithmetic and bit opcodes.
    pub(crate) fn binary<H: Host>(&mut self, host: &mut H, op: u32, a: Value, b: Value) -> Result<Value, Trap> {
        // `list + object` (and `-`, `|`, `&`, `^`) is the list operation: the object is an element (floor decals:
        // `T.decals + image`; host corpus `census_list_plus_object`).
        if matches!(a, Value::Obj(_)) || (matches!(b, Value::Obj(_)) && !matches!(a, Value::List(_))) {
            let name: &[u8] = match op {
                OP_ADD => b"operator+",
                OP_SUB => b"operator-",
                OP_MUL => b"operator*",
                OP_DIV => b"operator/",
                OP_MOD => b"operator%",
                OP_MODULO => b"operator%%",
                OP_POW => b"operator**",
                OP_BAND => b"operator&",
                OP_BOR => b"operator|",
                OP_BXOR => b"operator^",
                OP_LSHIFT => b"operator<<",
                OP_RSHIFT => b"operator>>",
                _ => b"",
            };
            if let Some(v) = self.user_proc(host, &a, name, vec![b.clone()])? {
                return Ok(v);
            }
            if matches!(a, Value::Obj(_)) {
                // No overload: the error DreamDaemon gives for `/datum + /datum`.
                return match host.operator(op, &a, &b) {
                    Ok(v) => Ok(v),
                    Err(_) => Err(self.op_error(host, op, &a, &b, false)),
                };
            }
            return host.operator(op, &a, &b).map_err(Trap::Runtime);
        }
        // An icon file plus, minus or times a colour or icon is a new icon resource (host corpus `icon_resource_arithmetic`).
        if matches!(a, Value::Res(_)) && matches!(op, OP_ADD | OP_SUB | OP_MUL) && host.is_icon(&a) {
            return host.operator(op, &a, &b).map_err(|_| self.op_error(host, op, &a, &b, false));
        }
        match op {
            OP_ADD => self.add(host, a, b),
            OP_SUB => self.sub(host, a, b),
            OP_BAND | OP_BOR | OP_BXOR if matches!(a, Value::List(_)) => self.list_set_op(host, op, &a, &b),
            _ => {
                let (x, y) = match (a.as_num(), b.as_num()) {
                    (Some(x), Some(y)) => (x, y),
                    _ => return Err(self.op_error(host, op, &a, &b, false)),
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
                            return Err(Trap::Runtime("Division by zero".into()));
                        }
                        (xi % yi) as f32
                    }
                    OP_MODULO => {
                        if y == 0.0 {
                            return Err(Trap::Runtime("Division by zero".into()));
                        }
                        x - y * (x / y).floor()
                    }
                    OP_POW => x.powf(y),
                    OP_BAND => (to_int(x) & to_int(y) & MASK24) as f32,
                    OP_BOR => ((to_int(x) | to_int(y)) & MASK24) as f32,
                    OP_BXOR => ((to_int(x) ^ to_int(y)) & MASK24) as f32,
                    OP_LSHIFT => {
                        let s = to_int(y);
                        if s < 0 {
                            x
                        } else if s >= 64 {
                            0.0
                        } else {
                            ((to_int(x) << s) & MASK24) as f32
                        }
                    }
                    OP_RSHIFT => {
                        let s = to_int(y);
                        if s < 0 {
                            x
                        } else if s >= 64 {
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

    /// `list & list`, `list | list`, `list ^ list` (a non-list right side is one element).
    /// `L & x`, `L | x`, `L ^ x`: each item keeps the association it had in the list it came from (host corpus
    /// `list_and_assoc`, `list_or_xor_assoc`).
    fn list_set_op<H: Host>(&mut self, host: &mut H, op: u32, a: &Value, b: &Value) -> Result<Value, Trap> {
        let Value::List(la) = a else { unreachable!() };
        let pairs = |l: &crate::list::DmList| -> Vec<(Value, Value)> {
            l.items.iter().enumerate().map(|(i, it)| (it.clone(), l.assoc.as_ref().map_or(Value::Null, |a| a[i].clone()))).collect()
        };
        let left = pairs(host.lists().get(*la).ok_or_else(|| Trap::Runtime("bad list".into()))?);
        // A null right side is one null element (host corpus `list_or_null_binary`: `list(1) | null` has two items,
        // `list(1, null) ^ null` one).
        let right: Vec<(Value, Value)> = match b {
            Value::List(lb) => pairs(host.lists().get(*lb).ok_or_else(|| Trap::Runtime("bad list".into()))?),
            other => vec![(other.clone(), Value::Null)],
        };
        let has = |v: &[(Value, Value)], x: &Value| v.iter().any(|y| y.0.dm_eq(x));
        let out: Vec<(Value, Value)> = match op {
            OP_BAND => left.iter().filter(|x| has(&right, &x.0)).cloned().collect(),
            OP_BOR => left.iter().cloned().chain(right.iter().filter(|x| !has(&left, &x.0)).cloned()).collect(),
            _ => left.iter().filter(|x| !has(&right, &x.0)).cloned().chain(right.iter().filter(|x| !has(&left, &x.0)).cloned()).collect(),
        };
        let mut list = crate::list::DmList::default();
        for (k, v) in out {
            if v.is_null() { list.push(k) } else { list.push_assoc(k, v) }
        }
        Ok(Value::List(host.lists().alloc(list)))
    }

    fn add<H: Host>(&mut self, host: &mut H, a: Value, b: Value) -> Result<Value, Trap> {
        match (&a, &b) {
            (Value::Str(x), Value::Str(y)) => {
                let mut out = x.to_vec();
                out.extend_from_slice(y);
                Ok(Value::bytes(&out))
            }
            // `"exposed" + null` is the text (host corpus `census_text_plus_null`).
            (Value::Str(_), Value::Null) => Ok(a),
            (Value::Str(_), _) => Err(self.op_error(host, OP_ADD, &a, &b, false)),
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
            _ => Err(self.op_error(host, OP_ADD, &a, &b, false)),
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
            _ => Err(self.op_error(host, OP_SUB, &a, &b, false)),
        }
    }

    /// `<`, `>`, `<=`, `>=` (opcodes 0x39, 0x3a, 0x3b, 0x3c).
    pub(crate) fn compare<H: Host>(&mut self, host: &mut H, op: u32, a: &Value, b: &Value) -> Result<bool, Trap> {
        if matches!(a, Value::Obj(_)) || matches!(b, Value::Obj(_)) {
            let name: &[u8] = match op {
                0x39 => b"operator<",
                0x3a => b"operator>",
                0x3b => b"operator<=",
                _ => b"operator>=",
            };
            if let Some(v) = self.user_proc(host, a, name, vec![b.clone()])? {
                return Ok(v.truthy());
            }
            return host.operator(op, a, b).map(|v| v.truthy()).map_err(Trap::Runtime);
        }
        let ord = match (a, b) {
            (Value::Str(x), Value::Str(y)) => x.cmp(y),
            _ => match (a.as_num(), b.as_num()) {
                (Some(x), Some(y)) => match x.partial_cmp(&y) {
                    Some(o) => o,
                    None => return Ok(false),
                },
                _ => {
                    return Err(Trap::Runtime(format!(
                        "type mismatch: cannot compare {} to {}",
                        self.src_text(host, a),
                        self.src_text(host, b)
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
        if let Value::Obj(_) = old {
            let name: &[u8] = match binop {
                OP_ADD => b"operator+=",
                OP_SUB => b"operator-=",
                OP_MUL => b"operator*=",
                OP_DIV => b"operator/=",
                _ => b"",
            };
            if let Some(v) = self.user_proc(host, &old, name, vec![rhs.clone()])? {
                return Ok(v);
            }
            if let Some(r) = host.operator_assign(binop, &old, &rhs) {
                return r.map_err(Trap::Runtime);
            }
        }
        if let Value::List(l) = old {
            // `L += x` of one plain value appends it: no item list is built (the common case, one push).
            if binop == OP_ADD && !matches!(rhs, Value::List(_) | Value::Null) {
                let Some(mut list) = host.lists().get_mut(l) else { return Err(Trap::Runtime("bad list".into())) };
                list.push(rhs);
                return Ok(Value::List(l));
            }
            // Each right-hand item with its association (a list's items keep theirs: host corpus `list_and_assoc`).
            let rhs_items: Vec<(Value, Value)> = match &rhs {
                Value::List(r) => host
                    .lists()
                    .get(*r)
                    .map(|x| x.items.iter().enumerate().map(|(i, it)| (it.clone(), x.assoc.as_ref().map_or(Value::Null, |a| a[i].clone()))).collect())
                    .unwrap_or_default(),
                // A null right side is one null element: `L += null` appends one and `L -= null` removes one (host corpus
                // `list_add_null`: the pipe network's `upserts += port_air(index)` keeps its triples aligned when a port has no
                // air); `L |= null` adds one the list does not hold (`list_or_null`: a clientless mob's null ckey in a beacon's
                // warned list, round2_tele_beacon_native_warning); `^=` and `&=` take it the same way.
                other => vec![(other.clone(), Value::Null)],
            };
            let store = host.lists();
            let Some(mut list) = store.get_mut(l) else { return Err(Trap::Runtime("bad list".into())) };
            let add = |list: &mut crate::list::ListMut<'_>, k: Value, v: Value| {
                if v.is_null() { list.push(k) } else { list.push_assoc(k, v) }
            };
            let add_plain = |list: &mut crate::list::DmList, k: Value, v: Value| {
                if v.is_null() { list.push(k) } else { list.push_assoc(k, v) }
            };
            match binop {
                OP_ADD => {
                    for (k, v) in rhs_items {
                        add(&mut list, k, v);
                    }
                }
                OP_SUB => {
                    for (v, _) in rhs_items {
                        list.remove_value(&v);
                    }
                }
                OP_BOR => {
                    // Membership is tested against the list as it was, so duplicates on the right stay.
                    let before = list.items.clone();
                    for (k, v) in rhs_items {
                        if !before.iter().any(|x| x.dm_eq(&k)) {
                            add(&mut list, k, v);
                        }
                    }
                }
                OP_BAND => {
                    let keep: Vec<(Value, Value)> = list
                        .items
                        .iter()
                        .enumerate()
                        .filter(|(_, i)| rhs_items.iter().any(|r| r.0.dm_eq(i)))
                        .map(|(n, i)| (i.clone(), list.assoc.as_ref().map_or(Value::Null, |a| a[n].clone())))
                        .collect();
                    let mut fresh = crate::list::DmList::default();
                    fresh.alist = list.alist;
                    fresh.vars_of = list.vars_of;
                    for (k, v) in keep {
                        add_plain(&mut fresh, k, v);
                    }
                    list.set_all(fresh);
                }
                OP_BXOR => {
                    for (k, v) in rhs_items {
                        if !list.remove_value(&k) {
                            add(&mut list, k, v);
                        }
                    }
                }
                _ => return Err(Trap::Runtime("Invalid list operation".into())),
            }
            return Ok(Value::List(l));
        }
        match self.binary(host, binop, old, rhs) {
            Err(Trap::Runtime(m)) if m.starts_with("type mismatch: ") || m.starts_with("Undefined operation: ") => {
                // The same error, spelled with the assignment operator (`"x" += 5`).
                Err(Trap::Runtime(aug_spelling(&m, binop)))
            }
            other => other,
        }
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

/// Rewrites `a + b` in an operator error to `a += b`.
fn aug_spelling(msg: &str, op: u32) -> String {
    let sym = match op {
        OP_ADD => " + ",
        OP_SUB => " - ",
        OP_MUL => " * ",
        OP_DIV => " / ",
        OP_MOD => " % ",
        OP_MODULO => " %% ",
        OP_POW => " ** ",
        OP_BAND => " & ",
        OP_BOR => " | ",
        OP_BXOR => " ^ ",
        OP_LSHIFT => " << ",
        _ => " >> ",
    };
    match msg.find(sym) {
        Some(p) => format!("{}{}={}{}", &msg[..p], &sym[..sym.len() - 1], " ", &msg[p + sym.len()..]),
        None => msg.to_string(),
    }
}

fn other_obj(v: &Value) -> &Value {
    v
}
