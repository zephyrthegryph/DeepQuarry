//! Test-only store check for the type-inference analysis (`runtime/docs/type_inference.md` section 9).
//!
//! Built only with the `infer-check` feature; a normal or production build has none of it, and the runtime never relies on
//! it: the analysis is used only where it proves every write statically. With the feature, every store of a value into a
//! local, an argument (at call entry), `.`, a return value, a global or an object's variable is described ([`Seen`]) and
//! handed to the installed [`StoreCheck`] (type-infer's `check::Checker`), which compares it with the inferred set and
//! records a violation. A violation is a bug in the analysis or a write it missed; the check is how the numbers are proven.

use std::cell::RefCell;

use rustydream_image::{ProcId, StrId, TypeId};

use crate::host::Host;
use crate::value::Value;

/// Where a value was stored.
#[derive(Clone, Copy, Debug)]
pub enum Place {
    Local(ProcId, u32),
    Arg(ProcId, u32),
    Dot(ProcId),
    Ret(ProcId),
    Global(u32),
    /// A variable of an object of this type (`None`: the world or an object with no type).
    Field(Option<TypeId>, StrId),
}

/// What a stored value is, in type-infer's kind bits (`lattice.rs`: 1 null, 2 number, 4 text, 8 object, 16 list, 32 type
/// path, 64 proc, 128 resource, 256 instance, 512 built default, 1024 an object's `vars` list, 2048 `global.vars`).
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    pub bits: u16,
    /// The object's type (an object), the bound object's type (a `vars` list), or the path's type (a type path).
    pub class: Option<TypeId>,
    /// The tag of a primitive path (`/list` 40).
    pub prim: u8,
}

pub trait StoreCheck {
    fn store(&mut self, place: Place, seen: Seen);
    /// The run is over: write what was found.
    fn finish(&mut self);
}

thread_local! {
    static CHECK: RefCell<Option<Box<dyn StoreCheck>>> = const { RefCell::new(None) };
}

pub fn install(c: Box<dyn StoreCheck>) {
    CHECK.with(|x| *x.borrow_mut() = Some(c));
}

pub fn finish() {
    CHECK.with(|x| {
        if let Some(c) = x.borrow_mut().as_mut() {
            c.finish();
        }
    });
}

pub fn seen<H: Host>(host: &mut H, v: &Value) -> Seen {
    let (bits, class, prim) = match v {
        Value::Null => (1, None, 0),
        Value::Num(_) => (2, None, 0),
        Value::Str(_) => (4, None, 0),
        Value::Obj(o) => (8, host.type_of(*o), 0),
        Value::List(l) => match host.lists().get(*l).and_then(|x| x.vars_of) {
            Some(o) => (1024, host.type_of(o), 0),
            None => (16, None, 0),
        },
        Value::Type { ty, .. } => (32, Some(*ty), 0),
        Value::Prim(t) => (32, None, *t),
        Value::Proc(_) => (64, None, 0),
        Value::Res(_) => (128, None, 0),
        Value::Inst(_) => (256, None, 0),
        Value::Hidden(_) => (512, None, 0),
        Value::GlobalVars => (2048, None, 0),
    };
    Seen { bits, class, prim }
}

/// Report a store to the installed check (nothing when none is installed).
#[inline]
pub fn note<H: Host>(host: &mut H, place: Place, v: &Value) {
    let on = CHECK.with(|x| x.borrow().is_some());
    if !on {
        return;
    }
    let s = seen(host, v);
    CHECK.with(|x| {
        if let Some(c) = x.borrow_mut().as_mut() {
            c.store(place, s);
        }
    });
}
