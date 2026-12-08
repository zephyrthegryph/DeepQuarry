//! The value lattice: a set of value kinds, with the class of an object (nearest common ancestor on join), the type a
//! type-path value names, the object a bound `vars` list belongs to, and one constant text or proc when only one is
//! possible. `runtime/docs/type_inference.md` section 2.

use crate::hier::Hier;

pub const NULL: u16 = 1;
pub const NUM: u16 = 2;
pub const STR: u16 = 4;
/// An object (datum, atom, client, world, image, matrix, icon, ...): `obj` is its class.
pub const OBJ: u16 = 8;
/// A list or alist (not bound to an object).
pub const LIST: u16 = 16;
/// A type path value (`/obj/x`, or a primitive path `/list`): `ty` names it.
pub const TYPE: u16 = 32;
/// A proc path value: `p` names it.
pub const PROC: u16 = 64;
/// A cache resource (icon, sound, file).
pub const RES: u16 = 128;
/// A map-style instance prototype (`/obj/x{name = "y"}` as a value).
pub const INST: u16 = 256;
/// `initial()` of a default built at creation (`Value::Hidden`).
pub const HIDDEN: u16 = 512;
/// An object's `vars` list: `vars` is the object's class. A store into it writes the object's variable by name.
pub const VARS: u16 = 1024;
/// The global `vars` list: a store into it writes a global by name.
pub const GVARS: u16 = 2048;

pub const ALL: u16 = 4095;
/// Everything a value from a source the analysis does not follow can be, except the two bound `vars` lists, which only
/// a `vars` read makes (the analysis follows where they go; `Model::escaped`).
pub const OPAQUE: u16 = ALL & !(VARS | GVARS);

/// A class or a symbol: `ANY` is "any", anything else an image index.
pub const ANY: u32 = u32::MAX;
/// A proc value of any proc whose path appears as a constant in the program (`Const::Proc`).
pub const ANY_TAKEN: u32 = u32::MAX - 1;
/// In `AVal::s`: the text is one of the program's literal texts (two different literals joined), not a computed one.
pub const LIT: u32 = u32::MAX - 1;
/// A type id for a primitive path (`/list`, `/savefile`, ...): the tag in the low byte.
pub const PRIM: u32 = 0x8000_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AVal {
    pub bits: u16,
    pub obj: u32,
    pub ty: u32,
    pub vars: u32,
    /// The one text this can be (a `StrId`), or `ANY`.
    pub s: u32,
    /// The one proc this can be, `ANY_TAKEN`, or `ANY` (any proc at all: `text2path`).
    pub p: u32,
}

impl Default for AVal {
    fn default() -> Self {
        AVal::BOT
    }
}

impl AVal {
    pub const BOT: AVal = AVal { bits: 0, obj: ANY, ty: ANY, vars: ANY, s: ANY, p: ANY };
    pub const NULLV: AVal = AVal { bits: NULL, ..AVal::BOT };
    pub const NUMV: AVal = AVal { bits: NUM, ..AVal::BOT };
    pub const STRV: AVal = AVal { bits: STR, ..AVal::BOT };
    pub const LISTV: AVal = AVal { bits: LIST, ..AVal::BOT };
    pub const OPAQUEV: AVal = AVal { bits: OPAQUE, ..AVal::BOT };

    pub fn bits(bits: u16) -> AVal {
        AVal { bits, ..AVal::BOT }
    }
    pub fn obj(c: u32) -> AVal {
        AVal { bits: OBJ, obj: c, ..AVal::BOT }
    }
    pub fn ty(t: u32) -> AVal {
        AVal { bits: TYPE, ty: t, ..AVal::BOT }
    }
    pub fn text(s: u32) -> AVal {
        AVal { bits: STR, s, ..AVal::BOT }
    }
    pub fn proc(p: u32) -> AVal {
        AVal { bits: PROC, p, ..AVal::BOT }
    }
    pub fn vars(c: u32) -> AVal {
        AVal { bits: VARS, vars: c, ..AVal::BOT }
    }
    /// The one literal text this can be, if any.
    pub fn one_text(&self) -> Option<u32> {
        (self.has(STR) && self.s != ANY && self.s != LIT).then_some(self.s)
    }
    pub fn has(&self, b: u16) -> bool {
        self.bits & b != 0
    }
    pub fn is_bot(&self) -> bool {
        self.bits == 0
    }
    /// Canonical form: a field whose bit is clear reads `ANY`, so equal sets compare equal.
    pub fn norm(mut self) -> AVal {
        if !self.has(OBJ) {
            self.obj = ANY;
        }
        if !self.has(TYPE) {
            self.ty = ANY;
        }
        if !self.has(VARS) {
            self.vars = ANY;
        }
        if !self.has(STR) {
            self.s = ANY;
        }
        if !self.has(PROC) {
            self.p = ANY;
        }
        self
    }
    pub fn with(mut self, b: u16) -> AVal {
        self.bits |= b;
        self
    }
    pub fn without(mut self, b: u16) -> AVal {
        self.bits &= !b;
        self.norm()
    }
}

fn join_sym(a: u32, b: u32) -> u32 {
    if a == b {
        a
    } else if a == ANY || b == ANY {
        ANY
    } else {
        ANY_TAKEN
    }
}

fn join_text(a: u32, b: u32) -> u32 {
    if a == b {
        a
    } else if a == ANY || b == ANY {
        ANY
    } else {
        LIT
    }
}

impl Hier {
    pub fn join(&self, a: AVal, b: AVal) -> AVal {
        if a.bits == 0 {
            return b;
        }
        if b.bits == 0 {
            return a;
        }
        let mut r = AVal { bits: a.bits | b.bits, ..AVal::BOT };
        r.obj = match (a.has(OBJ), b.has(OBJ)) {
            (true, true) => self.nca(a.obj, b.obj),
            (true, false) => a.obj,
            (false, true) => b.obj,
            _ => ANY,
        };
        r.ty = match (a.has(TYPE), b.has(TYPE)) {
            (true, true) => self.nca(a.ty, b.ty),
            (true, false) => a.ty,
            (false, true) => b.ty,
            _ => ANY,
        };
        r.vars = match (a.has(VARS), b.has(VARS)) {
            (true, true) => self.nca(a.vars, b.vars),
            (true, false) => a.vars,
            (false, true) => b.vars,
            _ => ANY,
        };
        r.s = match (a.has(STR), b.has(STR)) {
            (true, true) => join_text(a.s, b.s),
            (true, false) => a.s,
            (false, true) => b.s,
            _ => ANY,
        };
        r.p = match (a.has(PROC), b.has(PROC)) {
            (true, true) => join_sym(a.p, b.p),
            (true, false) => a.p,
            (false, true) => b.p,
            _ => ANY,
        };
        r
    }

    /// `a` joined into `*into`; true when it grew.
    pub fn join_into(&self, into: &mut AVal, a: AVal) -> bool {
        let j = self.join(*into, a);
        if j != *into {
            *into = j;
            true
        } else {
            false
        }
    }

    /// Is every value of `a` a value of `b` (the instrumented check and the tests use this; `b` is the inferred set).
    pub fn leq(&self, a: AVal, b: AVal) -> bool {
        self.join(a, b) == b
    }

    /// The text a set prints as: `num|null`, `obj(/obj/item)`, ...
    pub fn show(&self, v: AVal, image: &rustydream_image::ProgramImage) -> String {
        if v.bits == 0 {
            return "never".into();
        }
        if v.bits & OPAQUE == OPAQUE && v.obj == ANY && v.ty == ANY {
            return if v.has(VARS) { "unknown+vars".into() } else { "unknown".into() };
        }
        let mut parts = Vec::new();
        let cls = |c: u32| -> String {
            if c == ANY {
                "any".into()
            } else if c & PRIM != 0 && c != ANY && c != ANY_TAKEN {
                format!("prim{}", c & 0xff)
            } else {
                image.text(image.types[c as usize].path)
            }
        };
        for (b, n) in [(NUM, "num"), (STR, "text"), (LIST, "list"), (RES, "resource"), (INST, "instance"), (HIDDEN, "hidden"), (GVARS, "global.vars")] {
            if v.has(b) {
                if b == STR && v.s == LIT {
                    parts.push("text(literal)".into());
                } else if b == STR && v.s != ANY {
                    parts.push(format!("text({:?})", image.text(rustydream_image::StrId(v.s))));
                } else {
                    parts.push(n.to_string());
                }
            }
        }
        if v.has(OBJ) {
            parts.push(format!("obj({})", cls(v.obj)));
        }
        if v.has(TYPE) {
            parts.push(format!("path({})", cls(v.ty)));
        }
        if v.has(PROC) {
            parts.push(match v.p {
                ANY => "proc(any)".into(),
                ANY_TAKEN => "proc(taken)".into(),
                p => format!("proc({})", image.procs[p as usize].path.map(|s| image.text(s)).unwrap_or_default()),
            });
        }
        if v.has(VARS) {
            parts.push(format!("vars({})", cls(v.vars)));
        }
        if v.has(NULL) {
            parts.push("null".into());
        }
        parts.join("|")
    }
}
