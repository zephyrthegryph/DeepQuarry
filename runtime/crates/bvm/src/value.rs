//! The interpreter's value model.
//!
//! BYOND numbers are 32-bit floats, text is a byte string, and everything
//! else is a handle: objects live in the [`crate::Host`], lists in a
//! [`crate::ListStore`]. Types, procs and resources are symbolic image ids.

use std::sync::Arc;

use rustydream_image::{ProcId, ResId, TypeId};

use crate::ids::{ListId, ObjId};

/// Byte string with cheap clones.
pub type Text = Arc<[u8]>;

#[derive(Clone, Debug)]
pub enum Value {
    Null,
    Num(f32),
    Str(Text),
    /// An object (datum, atom, client, ...) owned by the host.
    Obj(ObjId),
    List(ListId),
    /// A type path value; `tag` is the `.dmb` root category tag (see `image::Const::Type`).
    Type { tag: u8, ty: TypeId },
    /// A native primitive type (`/list` = 40, `/savefile` = 36, `/file` = 39, `/client` = 59).
    Prim(u8),
    /// A proc path value.
    Proc(ProcId),
    Res(ResId),
    /// A map-style instance prototype (`image::Const::Instance`).
    Inst(u32),
    /// An initializer-built token (`image::Const::Hidden`).
    Hidden(u32),
    /// The global `vars` list.
    GlobalVars,
}

impl Value {
    pub fn text(s: &str) -> Value {
        Value::Str(Arc::from(s.as_bytes()))
    }
    pub fn bytes(b: &[u8]) -> Value {
        Value::Str(Arc::from(b))
    }
    pub fn num(n: impl Into<f64>) -> Value {
        Value::Num(n.into() as f32)
    }
    pub fn bool(b: bool) -> Value {
        Value::Num(if b { 1.0 } else { 0.0 })
    }
    pub fn is_null(&self) -> bool {
        matches!(self, Value::Null)
    }

    /// DM truthiness: null, 0 and "" are false; everything else is true
    /// (an empty list is still true).
    pub fn truthy(&self) -> bool {
        match self {
            Value::Null => false,
            Value::Num(n) => *n != 0.0,
            Value::Str(s) => !s.is_empty(),
            _ => true,
        }
    }

    /// Numeric value for arithmetic: null is 0, non-numbers are `None`.
    pub fn as_num(&self) -> Option<f32> {
        match self {
            Value::Null => Some(0.0),
            Value::Num(n) => Some(*n),
            _ => None,
        }
    }

    /// Equality as `==` sees it: null equals 0, numbers compare as floats,
    /// text is exact, handles compare by identity.
    pub fn dm_eq(&self, other: &Value) -> bool {
        use Value::*;
        match (self, other) {
            (Null, Null) => true,
            (Num(a), Num(b)) => a == b,
            (Str(a), Str(b)) => a == b,
            (Obj(a), Obj(b)) => a == b,
            (List(a), List(b)) => a == b,
            (Type { ty: a, .. }, Type { ty: b, .. }) => a == b,
            (Prim(a), Prim(b)) => a == b,
            (Proc(a), Proc(b)) => a == b,
            (Res(a), Res(b)) => a == b,
            (Inst(a), Inst(b)) => a == b,
            (Hidden(a), Hidden(b)) => a == b,
            (GlobalVars, GlobalVars) => true,
            _ => false,
        }
    }

    /// Equivalence as `~=` sees it: `==` here (text stays case-sensitive in 516.1687); lists are
    /// compared element-wise by the caller, which owns the list store.
    pub fn dm_equiv(&self, other: &Value) -> bool {
        self.dm_eq(other)
    }

    pub fn kind_name(&self) -> &'static str {
        match self {
            Value::Null => "null",
            Value::Num(_) => "number",
            Value::Str(_) => "text",
            Value::Obj(_) => "object",
            Value::List(_) => "list",
            Value::Type { .. } | Value::Prim(_) => "type",
            Value::Proc(_) => "proc",
            Value::Res(_) => "resource",
            Value::Inst(_) => "instance",
            Value::Hidden(_) => "hidden",
            Value::GlobalVars => "global vars",
        }
    }
}

/// How BYOND prints a number in text: integers up to 2^24 in full, anything else `%.6g`
/// (checked against DreamDaemon 516.1687: `"[1000000]"` is `1000000`, `"[21000000]"` is `2.1e+07`).
pub fn format_number(n: f32) -> String {
    if n.is_finite() && n.fract() == 0.0 && n.abs() <= 16_777_216.0 {
        return format!("{}", n as i64);
    }
    format_sig(n as f64, 6)
}

/// C's `%.{digits}g` for a finite or non-finite double.
pub fn format_sig(x: f64, digits: usize) -> String {
    if x.is_nan() {
        // The x86 default NaN (inf - inf) carries the sign bit; Windows prints it as `-nan(ind)`.
        return if x.is_sign_negative() { "-nan(ind)".into() } else { "nan".into() };
    }
    if x.is_infinite() {
        return if x > 0.0 { "inf".into() } else { "-inf".into() };
    }
    if x == 0.0 {
        return "0".into();
    }
    let digits = digits.max(1);
    // Scientific rendering gives the exponent after rounding to `digits` digits.
    let sci = format!("{:.*e}", digits - 1, x);
    let (mant, exp) = sci.split_once('e').expect("scientific format");
    let exp: i32 = exp.parse().expect("exponent");
    let trim = |s: &str| -> String {
        if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            s.to_string()
        }
    };
    if exp < -4 || exp >= digits as i32 {
        let sign = if exp < 0 { '-' } else { '+' };
        format!("{}e{}{:02}", trim(mant), sign, exp.abs())
    } else {
        let decimals = (digits as i32 - 1 - exp).max(0) as usize;
        trim(&format!("{:.*}", decimals, x))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_print_with_six_significant_digits() {
        assert_eq!(format_number(0.0), "0");
        assert_eq!(format_number(5.0), "5");
        assert_eq!(format_number(-5.0), "-5");
        assert_eq!(format_number(0.1), "0.1");
        assert_eq!(format_number(1.5), "1.5");
        assert_eq!(format_number(123456.0), "123456");
        assert_eq!(format_number(1234567.0), "1234567");
        assert_eq!(format_number(1.0e8), "1e+08");
        assert_eq!(format_number(1000000.0), "1000000");
        assert_eq!(format_number(0.0001), "0.0001");
        assert_eq!(format_number(0.00001), "1e-05");
        assert_eq!(format_number(3.14159265), "3.14159");
        assert_eq!(format_number(100.0), "100");
        assert_eq!(format_number(1.0 / 3.0), "0.333333");
    }

    #[test]
    fn null_equals_zero_and_text_is_exact() {
        assert!(!Value::Null.dm_eq(&Value::Num(0.0)));
        assert!(!Value::Null.dm_eq(&Value::text("")));
        assert!(!Value::text("A").dm_eq(&Value::text("a")));
        assert!(!Value::text("A").dm_equiv(&Value::text("a")));
    }

    #[test]
    fn truthiness() {
        assert!(!Value::Null.truthy());
        assert!(!Value::Num(0.0).truthy());
        assert!(!Value::text("").truthy());
        assert!(Value::text("a").truthy());
        assert!(Value::List(ListId(0)).truthy());
    }
}
