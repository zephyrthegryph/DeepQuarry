//! Everything the interpreter needs from the world.
//!
//! The interpreter owns values, frames, globals and (through [`ListStore`])
//! lists. The host owns objects: their variables, type, lifetime, the output
//! channels and every built-in that touches the world (movement, views,
//! icons, files, windows, ...). A host method that fails returns a message;
//! the interpreter turns it into a DM runtime error.

use rustydream_image::{Operand, StrId, TypeId};

use crate::ids::{ListId, ObjId};
use crate::list::ListStore;
use crate::value::Value;

pub type HostResult<T> = Result<T, String>;

/// A variable name: the image string id and its bytes.
#[derive(Clone, Copy, Debug)]
pub struct Name<'a> {
    pub id: StrId,
    pub text: &'a [u8],
}

/// A stored variable's place, as [`Host::field_slot`] gives it.
#[derive(Clone, Copy, Debug)]
pub struct FieldSlot {
    pub lo: u32,
    pub hi: u32,
    pub slot: u32,
    /// A write is only the store (no tag registry, sight cache, appearance copy, ...).
    pub plain_write: bool,
}

pub trait Host {
    /// The list arena. The interpreter allocates and edits lists here.
    fn lists(&mut self) -> &mut ListStore;

    /// The generated native body installed for `proc` (`aot.rs`): a host type implements it as `vm.aot_body::<Self>(proc)`;
    /// the default (no generated code) interprets every proc.
    #[inline(always)]
    fn aot_body(&self, vm: &crate::vm::Vm, proc: rustydream_image::ProcId) -> Option<crate::aot::NativeBody<Self>>
    where
        Self: Sized,
    {
        let _ = (vm, proc);
        None
    }

    /// Calls `f(holder, value)` for every value a live object holds: its variables, its extra variables, and
    /// the object each one's `loc` makes it a content of (the container's reference to it). `RefCount` counts through this.
    fn visit_object_values(&mut self, f: &mut dyn FnMut(ObjId, &Value)) {
        let _ = f;
    }

    /// A counter that changes whenever any object is made or any object's variables, container or contents change (lists are
    /// followed by the list store's own dirty set). `None` (the default) means the host cannot say, and nothing is cached across calls.
    fn heap_generation(&mut self) -> Option<u64> {
        None
    }

    /// Was `obj` deleted with `del()`? DreamDaemon sets every reference to a deleted object to null; the interpreter reads one
    /// as null instead ([`crate::vm::Vm::live`]), which is the same for every reader since object ids are never reused.
    /// `isfile(v)` for a value the host made: a `file("path")` object (a compiled resource is a file without asking).
    fn is_file(&self, v: &Value) -> bool {
        let _ = v;
        false
    }

    /// `obj[key]` read on a built-in object with no `operator[]` (a savefile: `S["key"]` reads the entry). `None`: not indexable.
    fn index_object(&mut self, obj: &Value, key: &Value) -> Option<HostResult<Value>> {
        let _ = (obj, key);
        None
    }

    /// `isicon(v)`: an icon file (a resource of an image kind), an icon value or an `/icon` object.
    fn is_icon(&mut self, v: &Value) -> bool {
        let _ = v;
        false
    }

    fn is_deleted(&self, obj: ObjId) -> bool {
        let _ = obj;
        false
    }

    /// The host frees objects and lists nothing holds (runtime_speed_3, `lifetime.rs`): it counts every place where it keeps a
    /// value ([`crate::list::Counts`]: variable slots, its own tables, an atom's container). The default host does not, and nothing
    /// is freed.
    fn collects(&self) -> bool {
        false
    }

    /// May the reclaim step destroy `obj` now that no place holds it? (A real object; never the world or a pseudo-object.)
    fn collectable(&self, obj: ObjId) -> bool {
        let _ = obj;
        false
    }

    /// Free `obj`: release what its places hold (counts), forget it in the host's tables and give its id to the next object made.
    fn free_object(&mut self, obj: ObjId) {
        let _ = obj;
    }

    /// `obj`'s id is free (destroyed, not yet reused).
    fn is_free(&self, obj: ObjId) -> bool {
        let _ = obj;
        false
    }

    /// The reclaim step is about to free list `l`: forget it where the host caches it (an atom's `contents` list).
    fn list_freed(&mut self, l: ListId) {
        let _ = l;
    }

    /// Objects the host made on its own that the program must now construct: their type's initializer procs and `New()`
    /// (the turfs of a z-level `world.maxz` grew by). The interpreter takes them after a write to a `world` variable.
    fn take_host_created(&mut self) -> Vec<ObjId> {
        Vec::new()
    }

    /// `new /turf/x(T)` with `T` on the map replaces the turf at that cell in place (BYOND: the same reference, now of the
    /// new type with its defaults, keeping what it holds and its area). The host resets it and returns it for the
    /// interpreter to construct; `None` makes a fresh object (not a turf type, or `T` is not on the map).
    fn replace_turf(&mut self, ty: TypeId, at: &Value) -> Option<ObjId> {
        let _ = (ty, at);
        None
    }

    /// `new /obj/x(loc)`: BYOND puts a new movable in `loc` before its `New()` runs (so `/atom/New` overrides that never
    /// call `..()` still find themselves placed). Called once the object exists, before its initializers and `New()`.
    fn place_created(&mut self, obj: ObjId, loc: &Value) {
        let _ = (obj, loc);
    }

    /// The `world` object.
    fn world(&self) -> ObjId;

    /// Runtime type of an object.
    fn type_of(&self, obj: ObjId) -> Option<TypeId>;

    /// Allocate an object of `ty` with no variables set. The interpreter then
    /// applies the type's declared defaults with [`Host::set_var`], runs the
    /// type's initializer proc and `New()`.
    fn new_object(&mut self, ty: TypeId) -> HostResult<ObjId>;

    /// True when [`Host::new_object`] already gives the object its type's constant defaults (and does what writing them
    /// would do, such as registering a default `tag`): the interpreter then skips re-writing them one `set_var` at a time.
    fn new_object_has_defaults(&self) -> bool {
        false
    }

    /// `del(obj)`: the interpreter has already run nothing for it; call
    /// `Del()` semantics here (the host decides whether `Destroy`-like procs exist).
    fn delete_object(&mut self, obj: ObjId) -> HostResult<()>;

    /// Read a variable of an object (user variables and builtins such as `type`, `name`).
    fn get_var(&mut self, obj: ObjId, name: Name<'_>) -> HostResult<Value>;

    /// Write a variable of an object.
    fn set_var(&mut self, obj: ObjId, name: Name<'_>, value: Value) -> HostResult<()>;

    /// Where `obj`'s variable `name` is stored, for the interpreter's field cache ([`crate::vm::Vm`] `field_ic`): the slot and
    /// the guard, a range of the host's type keys ([`Host::slot_read`]) over which every object stores `name` at that slot. `None`
    /// (the default): not a plain stored variable (a built-in the host computes, an extra, a pseudo-object); the name path serves it.
    fn field_slot(&mut self, obj: ObjId, name: StrId) -> Option<FieldSlot> {
        let _ = (obj, name);
        None
    }

    /// The key [`Host::field_slot`] guards compare for type `ty` (its preorder number); `None` when the host has none.
    fn type_key(&self, ty: TypeId) -> Option<u32> {
        let _ = ty;
        None
    }

    /// The value at `slot` when `obj` is live and its type key lies in `lo..=hi`; `None` sends the read to [`Host::get_var`].
    /// Must answer exactly what `get_var` would for a slot [`Host::field_slot`] gave.
    #[inline]
    fn slot_read(&self, obj: ObjId, lo: u32, hi: u32, slot: u32) -> Option<Value> {
        let _ = (obj, lo, hi, slot);
        None
    }

    /// Write `slot` when `obj` is live and its type key lies in `lo..=hi` and the slot's write has no side effect
    /// ([`FieldSlot::plain_write`]); gives the value back otherwise, and the write goes to [`Host::set_var`].
    #[inline]
    fn slot_write(&mut self, obj: ObjId, lo: u32, hi: u32, slot: u32, value: Value) -> Result<(), Value> {
        let _ = (obj, lo, hi, slot);
        Err(value)
    }

    /// The value at plain storage slot `slot` of `obj` when it is live and has that slot, with no type guard: for a body's direct
    /// field site, whose receiver class the generator proved and whose slot the shared layout gave (aot-5, `runtime/docs/aot.md`
    /// "Fixed field positions"). `None` (a deleted object, one with no such storage) sends the site to the interpreter's op.
    #[inline]
    fn slot_get(&self, obj: ObjId, slot: u32) -> Option<Value> {
        let _ = (obj, slot);
        None
    }

    /// Store `value` at plain storage slot `slot` of a live `obj` that has it ([`Host::slot_get`]'s write: the slot is one whose
    /// write is a plain store); the value back otherwise.
    #[inline]
    fn slot_put(&mut self, obj: ObjId, slot: u32, value: Value) -> Result<(), Value> {
        let _ = (obj, slot);
        Err(value)
    }

    /// `initial(obj.name)` when the type chain declares no default for it.
    fn initial_var(&mut self, obj: ObjId, name: Name<'_>) -> HostResult<Value> {
        let _ = (obj, name);
        Ok(Value::Null)
    }

    /// Text of an object as `"[obj]"` prints it (its name, or its path).
    fn obj_text(&mut self, obj: ObjId) -> Vec<u8>;

    /// Text of a resource as `"[res]"` prints it: its file path (`icons/obj/device.dmi`). `None`: the host keeps no name for it
    /// (the text is empty).
    fn res_text(&mut self, res: rustydream_image::ResId) -> Option<Vec<u8>> {
        let _ = res;
        None
    }

    /// `length(F)` of a file value or a resource: its size in bytes (null for a file that does not exist). `None`: not a file
    /// (length 0).
    fn file_length(&mut self, v: &Value) -> Option<Value> {
        let _ = v;
        None
    }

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

    /// Asked after every host-class opcode: `Some(token)` parks the running fiber (a prompt waiting for a client's reply).
    /// The value the instruction pushed is a placeholder; the fiber sleeps and, each time it wakes, [`Host::park_answer`]
    /// says whether the answer has come (it then replaces the placeholder). The default never parks.
    fn take_park(&mut self) -> Option<u64> {
        None
    }

    /// The answer for a parked fiber's `token`, once there is one; `None`: still waiting.
    fn park_answer(&mut self, token: u64) -> Option<Value> {
        let _ = token;
        Some(Value::Null)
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

    /// `..()` reached a built-in that has to run DM code (a client's default `New` makes its mob and calls `Login()`): the host
    /// answers with the interpreter in hand, or `None` for the plain [`Host::call_parent`].
    fn call_parent_vm(&mut self, vm: &mut crate::vm::Vm, src: &Value, name: &[u8], args: &[Value]) -> Option<HostResult<Value>> {
        let _ = (vm, src, name, args);
        None
    }

    /// An arithmetic or comparison operator with an object operand
    /// (`matrix + matrix`, `vector * 2`). `op` is the opcode.
    fn operator(&mut self, op: u32, a: &Value, b: &Value) -> HostResult<Value> {
        let _ = (op, a, b);
        Err("host: operator on objects is not supported".into())
    }

    /// `item in container` when the container's elements do not hold it: `Some(true)` for what the host counts as in it anyway
    /// (an /image whose loc is the atom whose contents list this is: host corpus `image_loc_not_contents`).
    fn in_without_element(&mut self, container: &Value, item: &Value) -> bool {
        let _ = (container, item);
        false
    }

    /// `a ~= b` of two objects the host compares by value (`Some`: two /matrix with the same six numbers; host corpus
    /// `appearance_vars_equivalent`); `None` compares them by identity.
    fn objects_equivalent(&mut self, a: ObjId, b: ObjId) -> Option<bool> {
        let _ = (a, b);
        None
    }

    /// A list proc the host runs itself on `l` (`Some`), before the interpreter's own (`None`): `A.contents.Add(T)` moves `T`.
    fn list_proc_first(&mut self, l: ListId, name: &[u8], args: &[Value]) -> Option<HostResult<Value>> {
        let _ = (l, name, args);
        None
    }

    /// A list proc that can edit its list (`Add`, `Remove`, `Cut`, `Insert`, `Swap`, `Splice`, `RemoveAll`) ran on `l`: a host whose
    /// lists stand for something else (an atom's `contents`) applies the change.
    fn list_changed(&mut self, l: ListId) -> HostResult<()> {
        let _ = l;
        Ok(())
    }

    /// `a op= b` with an object `a` and no `operator op=` overload: `Some` when the host changes `a` in place (`icon += rgb`
    /// blends the left icon itself; host corpus `icon_arithmetic`) and gives the value to store. `None`: `a = a op b`.
    fn operator_assign(&mut self, op: u32, a: &Value, b: &Value) -> Option<HostResult<Value>> {
        let _ = (op, a, b);
        None
    }

    /// The elements `for(x in container)` visits when `container` is not a list
    /// (`world`, an atom's contents, a `/datum` type).
    fn contents(&mut self, container: &Value) -> HostResult<Vec<Value>> {
        let _ = container;
        Err("host: iteration over this value is not supported".into())
    }

    /// [`Host::contents`] for a `for` loop whose variable's type keeps only the categories in `mask` (IterLoad's filter: mob 1,
    /// obj 2, turf 32, area 256; 0 keeps everything). The interpreter still filters every item; a host may leave out items the
    /// filter would skip, in order, so `for(var/area/A in world)` or `for(var/turf/T in area)` does not build the whole world or
    /// the whole area. The default is the whole list.
    fn contents_for_loop(&mut self, container: &Value, mask: u32) -> HostResult<Vec<Value>> {
        let _ = mask;
        self.contents(container)
    }

    /// The value a `catch(e)` sees for a runtime error raised by the VM.
    fn runtime_exception(&mut self, message: &str) -> Value {
        Value::text(message)
    }

    /// The builtin variables of `obj` in the order `obj.vars` lists them after the declared ones, `tag`, `type`,
    /// `parent_type` and `vars` included where the kind puts them (an atom's blocks). Empty: a datum's four.
    fn builtin_var_names(&mut self, obj: ObjId) -> Vec<Vec<u8>> {
        let _ = obj;
        Vec::new()
    }

    /// `initial(T.name)` for a type value `T` whose chain declares no `name`: the type's builtin default (`name`, `desc`,
    /// `icon`, ... come from the type record, not from a declaration). `None`: the host has no such default.
    fn type_initial(&mut self, ty: TypeId, name: Name<'_>) -> Option<Value> {
        let _ = (ty, name);
        None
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
