//! `/matrix` values: the operation forms of `matrix()` (`matrix(m, x, y, MATRIX_SCALE)`, which the builtin `/matrix` procs
//! `Scale`, `Translate`, `Turn`, `Multiply`, `Add`, `Subtract`, `Invert` compile to) and the matrix operators (`A * B`, `M * n`,
//! `A + B`, `A - B`, `M / n`). A matrix is an object of the image's `/matrix` type whose six vars `a b c d e f` are the affine map
//! `x' = a x + b y + c`, `y' = d x + e y + f`. Results measured on DreamDaemon 516.1687 (host corpus `census_matrix_*`).

use rustydream_bvm::{Host, Name, ObjId, Value};

use crate::world::World;

/// `MATRIX_COPY` .. `MATRIX_INTERPOLATE`; `MATRIX_MODIFY` (128) writes the result into the first matrix and returns it.
const COPY: u32 = 0;
const MULTIPLY: u32 = 1;
const ADD: u32 = 2;
const SUBTRACT: u32 = 3;
const INVERT: u32 = 4;
const ROTATE: u32 = 5;
const SCALE: u32 = 6;
const TRANSLATE: u32 = 7;
const INTERPOLATE: u32 = 8;
const MODIFY: u32 = 128;

pub type M6 = [f32; 6];

const FIELDS: [&[u8]; 6] = [b"a", b"b", b"c", b"d", b"e", b"f"];

impl World {
    pub(crate) fn is_matrix(&self, v: &Value) -> bool {
        let Value::Obj(o) = v else { return false };
        match (self.types.by_path("/matrix"), self.obj(*o).ty) {
            (Some(m), Some(t)) => self.types.is_a(t, m),
            _ => false,
        }
    }

    pub(crate) fn matrix_read(&mut self, o: ObjId) -> Result<M6, String> {
        let mut out = [0.0; 6];
        for (i, f) in FIELDS.iter().enumerate() {
            let id = self.names.intern(f);
            out[i] = Host::get_var(self, o, Name { id, text: f })?.as_num().unwrap_or(0.0);
        }
        Ok(out)
    }

    pub(crate) fn matrix_write(&mut self, o: ObjId, m: M6) -> Result<(), String> {
        for (i, f) in FIELDS.iter().enumerate() {
            let id = self.names.intern(f);
            Host::set_var(self, o, Name { id, text: f }, Value::Num(m[i]))?;
        }
        Ok(())
    }

    /// A new `/matrix` object holding `m` (BYOND's matrix constructor is builtin: no DM `New()` runs for an operation's result).
    pub(crate) fn matrix_new(&mut self, m: M6) -> Result<Value, String> {
        let ty = self.types.by_path("/matrix").ok_or("matrix(): the program has no /matrix type")?;
        let o = self.create_object(ty);
        self.matrix_write(o, m)?;
        Ok(Value::Obj(o))
    }

    /// `matrix(m, args..., mode)`: the operation forms.
    pub(crate) fn matrix_op(&mut self, args: &[Value]) -> Result<Value, String> {
        let Some(Value::Obj(src)) = args.first() else { return Err("matrix(): the operation form needs a matrix".into()) };
        let src = *src;
        // `matrix(m)` alone is a copy.
        if args.len() == 1 {
            let m = self.matrix_read(src)?;
            return self.matrix_new(m);
        }
        let mode = args.last().and_then(Value::as_num).unwrap_or(0.0) as u32;
        let rest = &args[1..args.len() - 1];
        let m = self.matrix_read(src)?;
        let n = |i: usize| rest.get(i).and_then(Value::as_num);
        let out = match mode & !MODIFY {
            COPY => m,
            MULTIPLY => match rest.first() {
                Some(v @ Value::Obj(o)) if self.is_matrix(v) => {
                    let o = *o;
                    multiply(m, self.matrix_read(o)?)
                }
                Some(v) => {
                    let k = v.as_num().ok_or("matrix(): MATRIX_MULTIPLY needs a matrix or a number")?;
                    m.map(|x| x * k)
                }
                None => return Err("matrix(): MATRIX_MULTIPLY needs a matrix or a number".into()),
            },
            ADD | SUBTRACT => {
                let Some(Value::Obj(o)) = rest.first() else { return Err("matrix(): MATRIX_ADD/SUBTRACT needs a matrix".into()) };
                let o = *o;
                let b = self.matrix_read(o)?;
                let s = if mode & !MODIFY == ADD { 1.0 } else { -1.0 };
                std::array::from_fn(|i| m[i] + s * b[i])
            }
            INVERT => invert(m),
            ROTATE => rotate(m, n(0).unwrap_or(0.0)),
            SCALE => {
                let x = n(0).unwrap_or(1.0);
                let y = n(1).unwrap_or(x);
                [m[0] * x, m[1] * x, m[2] * x, m[3] * y, m[4] * y, m[5] * y]
            }
            TRANSLATE => {
                let x = n(0).unwrap_or(0.0);
                let y = n(1).unwrap_or(x);
                [m[0], m[1], m[2] + x, m[3], m[4], m[5] + y]
            }
            INTERPOLATE => return Err("host: matrix interpolation (MATRIX_INTERPOLATE) is not implemented".into()),
            other => return Err(format!("matrix(): unknown mode {other}")),
        };
        if mode & MODIFY != 0 {
            self.matrix_write(src, out)?;
            Ok(Value::Obj(src))
        } else {
            self.matrix_new(out)
        }
    }

    /// `a <op> b` with a matrix on the left: `*` and `/` by a matrix or a number, `+` and `-` by a matrix. `None`: not a matrix operation.
    pub(crate) fn matrix_operator(&mut self, op: u32, a: &Value, b: &Value) -> Option<Result<Value, String>> {
        if !self.is_matrix(a) {
            return None;
        }
        let Value::Obj(ao) = a else { return None };
        let ao = *ao;
        let r = (|| {
            let m = self.matrix_read(ao)?;
            let other = match b {
                Value::Obj(bo) if self.is_matrix(b) => Some(self.matrix_read(*bo)?),
                _ => None,
            };
            let k = b.as_num();
            let out: M6 = match (op, other, k) {
                (rustydream_bvm::arith::OP_MUL, Some(o), _) => multiply(m, o),
                (rustydream_bvm::arith::OP_MUL, None, Some(k)) => m.map(|x| x * k),
                (rustydream_bvm::arith::OP_DIV, Some(o), _) => multiply(m, invert(o)),
                (rustydream_bvm::arith::OP_DIV, None, Some(k)) => m.map(|x| x / k),
                (rustydream_bvm::arith::OP_ADD, Some(o), _) => std::array::from_fn(|i| m[i] + o[i]),
                (rustydream_bvm::arith::OP_SUB, Some(o), _) => std::array::from_fn(|i| m[i] - o[i]),
                _ => return Err("host: this operator on a matrix is not implemented".to_string()),
            };
            self.matrix_new(out)
        })();
        Some(r)
    }
}

/// `A * B`: A, then B (`x -> B(A(x))`).
pub fn multiply(a: M6, b: M6) -> M6 {
    [
        b[0] * a[0] + b[1] * a[3],
        b[0] * a[1] + b[1] * a[4],
        b[0] * a[2] + b[1] * a[5] + b[2],
        b[3] * a[0] + b[4] * a[3],
        b[3] * a[1] + b[4] * a[4],
        b[3] * a[2] + b[4] * a[5] + b[5],
    ]
}

/// Clockwise by `degrees`, applied after `m`.
pub fn rotate(m: M6, degrees: f32) -> M6 {
    let r = (degrees as f64).to_radians();
    let (s, c) = (r.sin() as f32, r.cos() as f32);
    multiply(m, [c, s, 0.0, -s, c, 0.0])
}

/// The inverse map (a singular matrix inverts to itself, as nothing better exists).
pub fn invert(m: M6) -> M6 {
    let det = m[0] * m[4] - m[1] * m[3];
    if det == 0.0 {
        return m;
    }
    let (a, b, d, e) = (m[4] / det, -m[1] / det, -m[3] / det, m[0] / det);
    [a, b, -(a * m[2] + b * m[5]), d, e, -(d * m[2] + e * m[5])]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn golden_forms() {
        // census_matrix_multiply: A=(1,2,3,4,5,6), B=(2,0,1,0,2,-1) -> 2 4 7 8 10 11.
        assert_eq!(multiply([1.0, 2.0, 3.0, 4.0, 5.0, 6.0], [2.0, 0.0, 1.0, 0.0, 2.0, -1.0]), [2.0, 4.0, 7.0, 8.0, 10.0, 11.0]);
        // census_matrix_turn: Turn(90) of the identity -> 0 1 0 -1 0 0.
        let t = rotate([1.0, 0.0, 0.0, 0.0, 1.0, 0.0], 90.0);
        let r: Vec<f32> = t.iter().map(|x| (x * 1000.0).round() / 1000.0).collect();
        assert_eq!(r, vec![0.0, 1.0, 0.0, -1.0, 0.0, 0.0]);
        let i = invert([2.0, 0.0, 1.0, 0.0, 2.0, 3.0]);
        assert_eq!(multiply([2.0, 0.0, 1.0, 0.0, 2.0, 3.0], i), [1.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
    }
}
