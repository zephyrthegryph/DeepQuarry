//! Everything the interpreter needs from the world.
//!
//! The interpreter owns values, frames, globals and (through [`ListStore`])
//! lists. The host owns objects: their variables, type, lifetime, the output
//! channels and every built-in that touches the world (movement, views,
//! icons, files, windows, ...). A host method that fails returns a message;
//! the interpreter turns it into a DM runtime error.

use rustydream_image::{Operand, StrId, TypeId};

use crate::ids::ObjId;
use crate::list::ListStore;
use crate::value::Value;

pub type HostResult<T> = Result<T, String>;

/// A variable name: the image string id and its bytes.
#[derive(Clone, Copy, Debug)]
pub struct Name<'a> {
    pub id: StrId,
    pub text: &'a [u8],
}

pub trait Host {
    /// The list arena. The interpreter allocates and edits lists here.
    fn lists(&mut self) -> &mut ListStore;

    /// Calls `f(holder, value)` for every value a live object holds: its variables, its extra variables, and
    /// the object each one's `loc` makes it a content of (the container's reference to it). `RefCount` counts through this.
    fn visit_object_values(&mut self, f: &mut dyn FnMut(ObjId, &Value)) {
        let _ = f;
    }

    /// The `world` object.
    fn world(&self) -> ObjId;

    /// Runtime type of an object.
    fn type_of(&self, obj: ObjId) -> Option<TypeId>;

    /// Allocate an object of `ty` with no variables set. The interpreter then
    /// applies the type's declared defaults with [`Host::set_var`], runs the
    /// type's initializer proc and `New()`.
    fn new_object(&mut self, ty: TypeId) -> HostResult<ObjId>;

    /// `del(obj)`: the interpreter has already run nothing for it; call
    /// `Del()` semantics here (the host decides whether `Destroy`-like procs exist).
    fn delete_object(&mut self, obj: ObjId) -> HostResult<()>;

    /// Read a variable of an object (user variables and builtins such as `type`, `name`).
    fn get_var(&mut self, obj: ObjId, name: Name<'_>) -> HostResult<Value>;

    /// Write a variable of an object.
    fn set_var(&mut self, obj: ObjId, name: Name<'_>, value: Value) -> HostResult<()>;

    /// `initial(obj.name)` when the type chain declares no default for it.
    fn initial_var(&mut self, obj: ObjId, name: Name<'_>) -> HostResult<Value> {
        let _ = (obj, name);
        Ok(Value::Null)
    }

    /// Text of an object as `"[obj]"` prints it (its name, or its path).
    fn obj_text(&mut self, obj: ObjId) -> Vec<u8>;

    /// `target << value`. `text` is the display text of `value`.
    fn output(&mut self, target: &Value, value: &Value, text: &[u8]) -> HostResult<()>;

    /// A host-class opcode with a fixed stack shape (see `ops.rs`): `args` are
    /// the popped values, bottom first. Return the value to push (ignored for
    /// opcodes that push nothing; for the flag-setting opcodes the truthiness
    /// of the result becomes the test flag).
    fn builtin(&mut self, opcode: u32, args: &[Value], operands: &[Operand]) -> HostResult<Value> {
        let _ = (args, operands);
        Err(format!("host: built-in opcode {opcode:#x} is not supported"))
    }

    /// The same call as [`Host::builtin`] with the interpreter that is running the instruction, for a built-in that
    /// has to read its globals or run DM code (`call_ext` into a native that calls back). The default ignores it.
    fn builtin_vm(&mut self, vm: &mut crate::vm::Vm, opcode: u32, args: &[Value], operands: &[Operand]) -> HostResult<Value> {
        let _ = vm;
        self.builtin(opcode, args, operands)
    }

    /// `new T(...)` for a type with a built-in constructor and no `New` of its own (`/image`): the arguments, positional
    /// and named, the built-in takes. The default ignores them.
    fn new_builtin_args(&mut self, obj: ObjId, pos: &[Value], named: &[(Vec<u8>, Value)]) -> HostResult<()> {
        let _ = (obj, pos, named);
        Ok(())
    }

    /// `new /savefile(...)`, `new /file(...)` and the other native primitive types: the value to push,
    /// or `None` when this host does not provide the type.
    fn new_prim(&mut self, prim: u8, args: &[Value]) -> HostResult<Option<Value>> {
        let _ = (prim, args);
        Ok(None)
    }

    /// A proc called on a receiver for which the image has no definition
    /// (`obj.Move()`, `usr.client.Topic()`, `list.Swap()` is handled by the core).
    /// `Ok(None)` means "no such proc".
    fn call_proc(&mut self, receiver: &Value, name: &[u8], args: &[Value]) -> HostResult<Option<Value>> {
        let _ = (receiver, name, args);
        Ok(None)
    }

    /// `..()` reached the top of the image's proc chain: the built-in
    /// implementation (`/atom/movable/New` setting `loc`, `Del`, ...).
    fn call_parent(&mut self, src: &Value, name: &[u8], args: &[Value]) -> HostResult<Value> {
        let _ = (src, name, args);
        Ok(Value::Null)
    }

    /// An arithmetic or comparison operator with an object operand
    /// (`matrix + matrix`, `vector * 2`). `op` is the opcode.
    fn operator(&mut self, op: u32, a: &Value, b: &Value) -> HostResult<Value> {
        let _ = (op, a, b);
        Err("host: operator on objects is not supported".into())
    }

    /// The elements `for(x in container)` visits when `container` is not a list
    /// (`world`, an atom's contents, a `/datum` type).
    fn contents(&mut self, container: &Value) -> HostResult<Vec<Value>> {
        let _ = container;
        Err("host: iteration over this value is not supported".into())
    }

    /// The value a `catch(e)` sees for a runtime error raised by the VM.
    fn runtime_exception(&mut self, message: &str) -> Value {
        Value::text(message)
    }

    /// A runtime error ended a fiber (diagnostics).
    fn report_error(&mut self, message: &str) {
        let _ = message;
    }

    /// The scheduler's clock (ticks) before each fiber slice; hosts serve `world.time` from it.
    fn set_clock(&mut self, now: f32) {
        let _ = now;
    }

    /// A text-macro marker byte after `0xff` in a format template (`\the`,
    /// `\he`, ...). `arg` is the value of the following slot, if the marker
    /// takes one. `None` keeps the two raw bytes in the text.
    fn format_marker(&mut self, marker: u8, arg: Option<&Value>) -> Option<Vec<u8>> {
        let _ = (marker, arg);
        None
    }
}
