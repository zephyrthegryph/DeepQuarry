//! The replacement table: a Rust function run in place of interpreting one DM proc body, the DM kept as the reference and the
//! fallback (`runtime/docs/replacements.md`).
//!
//! A [`Replacement`] names one exact proc definition by path. [`Vm::install_replacements`] resolves it against the image at load,
//! checks the hash lock (the covered bodies and the overrides below them must be what the Rust was written against), refuses one
//! whose covered bodies can sleep or that writes a tracked var without covering its setter, and fills [`Table::by_proc`]. The
//! interpreter's one check is in `Vm::enter` (every DM call) and `Vm::call_sync` (every host callback): an installed proc runs the
//! Rust function and its value is the call's result, with no frame. Dispatch is unchanged: only the registered definition is
//! replaced, a subtype's override runs as DM and its `..()` reaches the replacement through `enter`.
//!
//! Flags: `BWORLD_REPLACE=0` installs nothing, `BWORLD_REPLACE=a|b` only those names; `BWORLD_REPLACE_TRACE=<part>` logs each call
//! of a replacement whose name or proc path contains the text; `BWORLD_REPLACE_VERIFY=1` runs every `Pure` replacement and then
//! its DM body, and raises a runtime error when the results differ or the DM run wrote anything (`replace verify:` lines).

use std::sync::Arc;

use rustydream_image::{Const, Operand, ProcId, ProcOwner, ProgramImage, StrId, TypeId, Value as ImgValue, VarRef};

use crate::host::Host;
use crate::ids::ListId;
use crate::list::ListStore;
use crate::value::Value;
use crate::vm::{Fiber, Outcome, Trap, Vm};

/// What a replacement may do: `Pure` reads its arguments and what they reach and writes nothing (checked by the verify mode);
/// `Effectful` writes the world (proved by the paired on/off boot and its state digest).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Pure,
    Effectful,
}

/// A stored variable a replacement reads or writes, declared up front so it is resolved once at install. Index `i` of
/// [`Replacement::fields`] is `FieldKey(i)`.
#[derive(Clone, Copy, Debug)]
pub struct FieldDecl {
    /// The type that declares (or inherits) the var, by path.
    pub ty: &'static str,
    pub var: &'static str,
    /// The replacement writes it ([`Native::set`]). Refused at install when the var has a generated setter (`set_<var>`, the
    /// `TRACKED` form) that the replacement does not cover.
    pub write: bool,
}

/// Index into [`Replacement::fields`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldKey(pub u16);

/// Index into [`Replacement::types`]: a type resolved at install ([`Native::is_a`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TypeKey(pub u16);

/// Index into [`Replacement::calls`]: a proc name the replacement calls on an object ([`Native::call`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallKey(pub u16);

/// Index into [`Replacement::procs`]: a proc definition by exact path, resolved at install ([`Native::call_def`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcKey(pub u16);

/// Index into [`Replacement::globals`]: a global variable by name, resolved at install ([`Native::global`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlobalKey(pub u16);

pub type RunFn = fn(&mut Native<'_>, &Value, &Value, &Args) -> Result<Value, Trap>;

/// One Rust function standing in for one DM proc definition (and the helpers it covers).
pub struct Replacement {
    /// Short name: the `BWORLD_REPLACE` selector, the lock entry and the profile row.
    pub name: &'static str,
    /// The exact definition replaced, by its image path (`/datum/foo/proc/bar`; `/datum/foo/bar` for an override). A path the
    /// image lists more than once is written `path#k` (the k-th, from 0, in image order).
    pub proc: &'static str,
    /// Other definitions whose DM bodies this function also stands in for (a helper the loop calls per element): their bodies and
    /// override sets are locked too.
    pub covers: &'static [&'static str],
    pub kind: Kind,
    pub fields: &'static [FieldDecl],
    /// Proc names called on objects through [`Native::call`] (dynamic dispatch, as a DM call).
    pub calls: &'static [&'static str],
    /// Types by path the function tests values against ([`Native::is_a`], `istype()`); a missing one refuses the install.
    pub types: &'static [&'static str],
    /// Proc definitions by exact path (`path` or `path#k`, as `proc`) the function calls as DM calls with a given `src`
    /// ([`Native::call_def`]: a global proc, or a static call such as `CallGlob`). A missing one refuses the install. Calling
    /// one assumes nothing about its body: it runs as DM (or as its own replacement), so it is not locked.
    pub procs: &'static [&'static str],
    /// Global variables by name ([`Native::global`], [`Native::set_global`]); a missing one refuses the install.
    pub globals: &'static [&'static str],
    /// `(n, src, usr, args)`: the value the call returns. A runtime error (`Trap::Runtime`) ends the call as a DM error in the
    /// replaced proc would: logged, the caller goes on with null (unwound to a `try` when there is one).
    pub run: RunFn,
}

/// The caller's values at parameter positions (named arguments placed by name, as `bind_args` does) and which were given.
/// Missing parameters are null: default-argument expressions belong to the DM body, so the replacement applies them itself.
#[derive(Clone, Debug, Default)]
pub struct Args {
    pub vals: Vec<Value>,
    /// Bit `i`: parameter `i` was given (positions past 63 count as given when present).
    pub given: u64,
}

static NULL: Value = Value::Null;

impl Args {
    pub fn positional(vals: Vec<Value>) -> Args {
        let n = vals.len().min(64);
        let given = if n == 64 { u64::MAX } else { (1u64 << n) - 1 };
        Args { vals, given }
    }
    pub fn get(&self, i: usize) -> &Value {
        self.vals.get(i).unwrap_or(&NULL)
    }
    pub fn given(&self, i: usize) -> bool {
        if i >= 64 {
            return i < self.vals.len();
        }
        self.given & (1 << i) != 0
    }
}

/// No replacement for this proc ([`Table::by_proc`]).
pub(crate) const NONE: u32 = u32::MAX;

/// A field of an installed replacement: its name and its own entry (a dense site) in the field cache.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Field {
    name: StrId,
    site: u32,
}

pub(crate) struct Installed {
    pub rep: &'static Replacement,
    fields: Arc<[Field]>,
    calls: Arc<[StrId]>,
    types: Arc<[TypeId]>,
    procs: Arc<[ProcId]>,
    globals: Arc<[usize]>,
    pub calls_made: u64,
    pub nanos: u64,
    pub verified: u64,
    pub fallbacks: u64,
}

/// The table and its flags, owned by the [`Vm`].
#[derive(Default)]
pub struct Table {
    /// By proc index: an index into `installed`, or [`NONE`]. Empty when nothing is installed (the check is one bounds test).
    pub(crate) by_proc: Vec<u32>,
    pub(crate) installed: Vec<Installed>,
    trace: Option<String>,
    verify: bool,
    /// Verify mismatches so far (each also raised as a runtime error).
    pub verify_failures: u64,
    /// The image is a unit-test build ([`build_variant`]), set at install: a replacement whose DM differs between builds asks it.
    unit_test_build: bool,
}

impl Table {
    #[inline(always)]
    pub(crate) fn slot(&self, proc: ProcId) -> Option<u32> {
        match self.by_proc.get(proc.index()) {
            Some(&i) if i != NONE => Some(i),
            _ => None,
        }
    }
}

/// What [`Vm::install_replacements`] did; every stale or refused entry is also a line here and is printed by the boot.
#[derive(Debug, Default)]
pub struct InstallReport {
    pub installed: Vec<String>,
    /// `replace: stale <proc>: <why>` lines (the DM runs).
    pub stale: Vec<String>,
    /// `replace: refused <name>: <why>` lines (the DM runs).
    pub refused: Vec<String>,
    /// Not selected by `BWORLD_REPLACE`.
    pub skipped: Vec<String>,
}

impl InstallReport {
    pub fn summary(&self) -> String {
        format!(
            "replacements: {} installed, {} stale, {} refused, {} not selected{}",
            self.installed.len(),
            self.stale.len(),
            self.refused.len(),
            self.skipped.len(),
            if self.installed.is_empty() { String::new() } else { format!(" ({})", self.installed.join(", ")) }
        )
    }
}

/// The one door a replacement has to the world: fields, calls into DM, lists, objects, globals, text. Everything goes through
/// the interpreter's own paths (the field cache's guard, `read_field`/`write_obj_field_slow`, `find_proc`, `new_sync`), so the
/// behaviour is that of the DM it stands in for; only the speed differs.
pub struct Native<'a> {
    ops: &'a mut dyn Ops,
    fields: &'a [Field],
    calls: &'a [StrId],
    types: &'a [TypeId],
    procs: &'a [ProcId],
    globals: &'a [usize],
    /// The running replacement's name (errors name it).
    pub name: &'static str,
    proc: ProcId,
    index: u32,
}

impl Native<'_> {
    /// `obj.var` (a declared [`FieldDecl`]): the cache's guard and slot, else the name path.
    #[inline]
    pub fn get(&mut self, obj: &Value, key: FieldKey) -> Result<Value, Trap> {
        let f = self.fields[key.0 as usize];
        self.ops.read_field(obj, f.name, f.site)
    }
    /// `obj.var = v` (a declared [`FieldDecl`] with `write`).
    #[inline]
    pub fn set(&mut self, obj: &Value, key: FieldKey, v: Value) -> Result<(), Trap> {
        let f = self.fields[key.0 as usize];
        self.ops.write_field(obj, f.name, f.site, v)
    }
    /// `obj.name` by name: a var not declared up front, a built-in the host computes (`loc`, `type`, `contents`).
    pub fn get_named(&mut self, obj: &Value, name: &[u8]) -> Result<Value, Trap> {
        self.ops.read_named(obj, name)
    }
    /// `obj.proc(args)`: dynamic dispatch on the receiver, as a DM call. The callee may not sleep (a runtime error naming the
    /// replacement).
    pub fn call(&mut self, obj: &Value, key: CallKey, args: Vec<Value>) -> Result<Value, Trap> {
        let name = self.calls[key.0 as usize];
        self.ops.call_name(obj, name, args, self.name)
    }
    /// A proc by id (a global proc, or `..()`'s target found with [`Vm::parent_of`]), `src` given.
    pub fn call_proc(&mut self, proc: ProcId, src: Value, args: Vec<Value>) -> Result<Value, Trap> {
        self.ops.call_proc(proc, src, args, self.name)
    }
    /// Interpret the replaced DM body itself for this call (a case the Rust does not handle: it falls through to the reference).
    /// Counted per replacement (`fallbacks` in the profile row).
    pub fn fall_through(&mut self, src: &Value, usr: &Value, args: &Args) -> Result<Value, Trap> {
        self.ops.fall_through(self.index, self.proc, src.clone(), usr.clone(), args, self.name)
    }
    /// `istype(v, T)` for a declared type: an object of `T` or a subtype (a deleted object is null: false).
    #[inline]
    pub fn is_a(&mut self, v: &Value, key: TypeKey) -> bool {
        let t = self.types[key.0 as usize];
        match v {
            Value::Obj(o) => match self.ops.type_of(*o) {
                Some(ty) => self.ops.vm().is_subtype(ty, t),
                None => false,
            },
            _ => false,
        }
    }
    /// `new T(args)` run to completion.
    pub fn new_object(&mut self, ty: TypeId, args: Vec<Value>) -> Result<Value, Trap> {
        self.ops.new_object(ty, args)
    }
    pub fn lists(&mut self) -> &mut ListStore {
        self.ops.lists()
    }
    /// A list the replacement edited stands for something else on this host (an atom's `contents`): apply the change, as the
    /// interpreter does after an editing list proc.
    pub fn list_changed(&mut self, l: ListId) -> Result<(), Trap> {
        self.ops.list_changed(l)
    }
    /// The interpreter (image, strings, type tests).
    pub fn vm(&mut self) -> &mut Vm {
        self.ops.vm()
    }
    pub fn type_of(&mut self, v: &Value) -> Option<TypeId> {
        match v {
            Value::Obj(o) => self.ops.type_of(*o),
            _ => None,
        }
    }
    /// A deleted object reads as null ([`Vm::live`]).
    pub fn live(&mut self, v: Value) -> Value {
        self.ops.live(v)
    }
    /// `"[v]"`.
    pub fn to_text(&mut self, v: &Value) -> Vec<u8> {
        self.ops.to_text(v)
    }
    pub fn global_get(&mut self, name: &[u8]) -> Option<Value> {
        self.ops.vm().global_get(name)
    }
    pub fn global_set(&mut self, name: &[u8], v: Value) -> bool {
        self.ops.global_set(name, v)
    }
    /// A declared global ([`Replacement::globals`]).
    #[inline]
    pub fn global(&mut self, key: GlobalKey) -> Value {
        let i = self.globals[key.0 as usize];
        let v = self.ops.vm().globals[i].clone();
        self.ops.live(v)
    }
    /// `global = v` for a declared global, counted as the interpreter's own global write.
    pub fn set_global(&mut self, key: GlobalKey, v: Value) {
        let i = self.globals[key.0 as usize];
        self.ops.set_global_at(i, v)
    }
    /// A declared proc definition ([`Replacement::procs`]) called with `src`, as a DM call (`CallGlob`, a static call).
    pub fn call_def(&mut self, key: ProcKey, src: Value, args: Vec<Value>) -> Result<Value, Trap> {
        let p = self.procs[key.0 as usize];
        self.ops.call_proc(p, src, args, self.name)
    }
    /// The id of a declared proc definition (to compare with a `Value::Proc`).
    pub fn def_id(&self, key: ProcKey) -> ProcId {
        self.procs[key.0 as usize]
    }
    /// `call(obj, handler)(args)`: a proc path value runs that definition with `src` = obj; a text names a proc found on
    /// obj's type (a path's last segment). As the `CallName` opcode, without its search of a `set name` spelling.
    pub fn call_value(&mut self, obj: &Value, handler: &Value, args: Vec<Value>) -> Result<Value, Trap> {
        self.ops.call_value(obj, handler, args, self.name)
    }
    /// `list[key]` (or an object's `operator[]`), as the interpreter reads it.
    pub fn index(&mut self, list: &Value, key: &Value) -> Result<Value, Trap> {
        self.ops.index(list, key)
    }
    /// `list[key] = v`, as the interpreter writes it.
    pub fn set_index(&mut self, list: &Value, key: &Value, v: Value) -> Result<(), Trap> {
        self.ops.set_index(list, key, v)
    }
    /// `old <op>= rhs` with an augmented-assignment opcode (`0x45` AugAdd, `0x4b` AugBor, `0x4a` AugBand ...): the new value
    /// (a list is edited in place and returned). The caller stores it back where `old` came from.
    pub fn augment(&mut self, op: u32, old: Value, rhs: Value) -> Result<Value, Trap> {
        self.ops.augment(op, old, rhs)
    }
    /// A host built-in opcode (`IsTurf`, `GetStep`, ...) on `args`, as the interpreter runs it.
    pub fn builtin(&mut self, opcode: u32, args: &[Value]) -> Result<Value, Trap> {
        self.ops.builtin(opcode, args)
    }
    /// The exception value a `catch` receives for a runtime error `message`.
    pub fn runtime_exception(&mut self, message: &str) -> Value {
        self.ops.runtime_exception(message)
    }
    /// True on a unit-test build (`UNIT_TESTS`, [`build_variant`]): a replacement whose covered DM has `#ifdef UNIT_TESTS` code
    /// (a lock entry with `body@test` / `body@production` lines) does what the build being run does.
    pub fn unit_test_build(&mut self) -> bool {
        self.ops.vm().repl.unit_test_build
    }
    /// The `world` object.
    pub fn world(&mut self) -> Value {
        self.ops.world()
    }
}

/// The object-safe face of `(Vm, H)` a [`Native`] holds.
trait Ops {
    fn read_field(&mut self, obj: &Value, name: StrId, site: u32) -> Result<Value, Trap>;
    fn write_field(&mut self, obj: &Value, name: StrId, site: u32, v: Value) -> Result<(), Trap>;
    fn read_named(&mut self, obj: &Value, name: &[u8]) -> Result<Value, Trap>;
    fn call_name(&mut self, obj: &Value, name: StrId, args: Vec<Value>, from: &'static str) -> Result<Value, Trap>;
    fn call_proc(&mut self, proc: ProcId, src: Value, args: Vec<Value>, from: &'static str) -> Result<Value, Trap>;
    fn new_object(&mut self, ty: TypeId, args: Vec<Value>) -> Result<Value, Trap>;
    fn fall_through(&mut self, index: u32, proc: ProcId, src: Value, usr: Value, args: &Args, from: &'static str) -> Result<Value, Trap>;
    fn lists(&mut self) -> &mut ListStore;
    fn list_changed(&mut self, l: ListId) -> Result<(), Trap>;
    fn vm(&mut self) -> &mut Vm;
    fn type_of(&self, o: crate::ids::ObjId) -> Option<TypeId>;
    fn live(&self, v: Value) -> Value;
    fn to_text(&mut self, v: &Value) -> Vec<u8>;
    fn global_set(&mut self, name: &[u8], v: Value) -> bool;
    fn set_global_at(&mut self, i: usize, v: Value);
    fn call_value(&mut self, obj: &Value, handler: &Value, args: Vec<Value>, from: &'static str) -> Result<Value, Trap>;
    fn index(&mut self, list: &Value, key: &Value) -> Result<Value, Trap>;
    fn set_index(&mut self, list: &Value, key: &Value, v: Value) -> Result<(), Trap>;
    fn augment(&mut self, op: u32, old: Value, rhs: Value) -> Result<Value, Trap>;
    fn builtin(&mut self, opcode: u32, args: &[Value]) -> Result<Value, Trap>;
    fn runtime_exception(&mut self, message: &str) -> Value;
    fn world(&self) -> Value;
}

struct Ctx<'a, H: Host> {
    vm: &'a mut Vm,
    host: &'a mut H,
    usr: Value,
}

impl<H: Host> Ops for Ctx<'_, H> {
    fn read_field(&mut self, obj: &Value, name: StrId, site: u32) -> Result<Value, Trap> {
        let v = match obj {
            Value::Obj(o) => self.vm.read_obj_field_site(self.host, *o, name, site as usize)?,
            other => self.vm.read_field(self.host, other, name)?,
        };
        Ok(Vm::live(self.host, v))
    }
    fn write_field(&mut self, obj: &Value, name: StrId, site: u32, v: Value) -> Result<(), Trap> {
        match obj {
            Value::Obj(o) => {
                infer_note!(self.host, crate::infercheck::Place::Field(self.host.type_of(*o), name), &v);
                let Some(v) = self.vm.write_obj_field_fast_at(self.host, *o, site as usize, v) else { return Ok(()) };
                self.vm.write_obj_field_slow(self.host, *o, name, crate::fieldic::dense_key(site as usize), site as usize, v)
            }
            Value::Null => Err(Trap::Runtime(format!("Cannot modify null.{}.", String::from_utf8_lossy(self.vm.image.string(name))))),
            other => Err(Trap::Runtime(format!("Cannot modify {}.{}.", other.kind_name(), String::from_utf8_lossy(self.vm.image.string(name))))),
        }
    }
    fn read_named(&mut self, obj: &Value, name: &[u8]) -> Result<Value, Trap> {
        let Some(id) = self.vm.find_str(name) else {
            return Err(Trap::Runtime(format!("undefined variable {}", String::from_utf8_lossy(name))));
        };
        let v = self.vm.read_field(self.host, obj, id)?;
        Ok(Vm::live(self.host, v))
    }
    fn call_name(&mut self, obj: &Value, name: StrId, args: Vec<Value>, from: &'static str) -> Result<Value, Trap> {
        let recv = Vm::live(self.host, obj.clone());
        let found = match &recv {
            Value::Obj(o) => match self.host.type_of(*o) {
                Some(ty) => self.vm.find_proc(ty, name),
                None if *o == self.host.world() => self.vm.world_procs.get(&name).copied(),
                None => None,
            },
            Value::Null => {
                return Err(Trap::Runtime(format!("Cannot execute null.{}().", String::from_utf8_lossy(self.vm.image.string(name)))));
            }
            _ => None,
        };
        match found {
            Some(p) => self.vm.nested_call(self.host, p, recv, self.usr.clone(), args, from),
            None => {
                let text = self.vm.image.string(name).to_vec();
                match self.host.call_proc(&recv, &text, &args).map_err(Trap::Runtime)? {
                    Some(v) => Ok(v),
                    None => Err(Trap::Runtime(format!("undefined proc: {}.{}()", recv.kind_name(), String::from_utf8_lossy(&text)))),
                }
            }
        }
    }
    fn call_proc(&mut self, proc: ProcId, src: Value, args: Vec<Value>, from: &'static str) -> Result<Value, Trap> {
        self.vm.nested_call(self.host, proc, src, self.usr.clone(), args, from)
    }
    fn fall_through(&mut self, index: u32, proc: ProcId, src: Value, usr: Value, args: &Args, from: &'static str) -> Result<Value, Trap> {
        self.vm.repl.installed[index as usize].fallbacks += 1;
        let dm_args = self.vm.dm_args(proc, args);
        self.vm.nested_dm(self.host, proc, src, usr, dm_args, from)
    }
    fn new_object(&mut self, ty: TypeId, args: Vec<Value>) -> Result<Value, Trap> {
        self.vm.new_sync(self.host, ty, args).map_err(|e| Trap::Runtime(e.message))
    }
    fn lists(&mut self) -> &mut ListStore {
        self.host.lists()
    }
    fn list_changed(&mut self, l: ListId) -> Result<(), Trap> {
        self.host.list_changed(l).map_err(Trap::Runtime)
    }
    fn vm(&mut self) -> &mut Vm {
        self.vm
    }
    fn type_of(&self, o: crate::ids::ObjId) -> Option<TypeId> {
        self.host.type_of(o)
    }
    fn live(&self, v: Value) -> Value {
        Vm::live(self.host, v)
    }
    fn to_text(&mut self, v: &Value) -> Vec<u8> {
        self.vm.to_text(self.host, v)
    }
    fn global_set(&mut self, name: &[u8], v: Value) -> bool {
        self.vm.global_set(self.host, name, v)
    }
    fn set_global_at(&mut self, i: usize, v: Value) {
        self.vm.globals_gen += 1;
        Vm::store_counted(self.host, &mut self.vm.globals[i], v);
    }
    fn call_value(&mut self, obj: &Value, handler: &Value, args: Vec<Value>, from: &'static str) -> Result<Value, Trap> {
        match handler {
            Value::Proc(p) => self.vm.nested_call(self.host, *p, obj.clone(), self.usr.clone(), args, from),
            Value::Str(n) => {
                let mut short: &[u8] = n;
                for marker in [&b"/proc/"[..], &b"/verb/"[..]] {
                    if let Some(at) = n.windows(marker.len()).rposition(|w| w == marker) {
                        short = &n[at + marker.len()..];
                    }
                }
                let undefined = || Trap::Runtime(format!("undefined proc: {}", String::from_utf8_lossy(n)));
                let id = self.vm.proc_name_id(short).ok_or_else(undefined)?;
                let recv = Vm::live(self.host, obj.clone());
                let found = match &recv {
                    Value::Obj(o) => self.host.type_of(*o).and_then(|ty| self.vm.find_proc(ty, id)),
                    _ => None,
                };
                match found {
                    Some(p) => self.vm.nested_call(self.host, p, recv, self.usr.clone(), args, from),
                    None => Err(undefined()),
                }
            }
            _ => Err(Trap::Runtime("bad proc".into())),
        }
    }
    fn index(&mut self, list: &Value, key: &Value) -> Result<Value, Trap> {
        let v = self.vm.index_value(self.host, list, key)?;
        Ok(Vm::live(self.host, v))
    }
    fn set_index(&mut self, list: &Value, key: &Value, v: Value) -> Result<(), Trap> {
        self.vm.set_index_value(self.host, list, key, v)
    }
    fn augment(&mut self, op: u32, old: Value, rhs: Value) -> Result<Value, Trap> {
        self.vm.augment(self.host, op, old, rhs)
    }
    fn builtin(&mut self, opcode: u32, args: &[Value]) -> Result<Value, Trap> {
        self.host.builtin_vm(self.vm, opcode, args, &[]).map_err(Trap::Runtime)
    }
    fn runtime_exception(&mut self, message: &str) -> Value {
        self.host.runtime_exception(message)
    }
    fn world(&self) -> Value {
        Value::Obj(self.host.world())
    }
}

/// Selection by `BWORLD_REPLACE`.
enum Select {
    All,
    None,
    Names(Vec<String>),
}

fn select_from_env() -> Select {
    match std::env::var("BWORLD_REPLACE") {
        Err(_) => Select::All,
        Ok(s) if s.trim() == "0" || s.trim().is_empty() => Select::None,
        Ok(s) if s.trim() == "1" || s.trim() == "all" => Select::All,
        Ok(s) => Select::Names(s.split('|').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()),
    }
}

impl Vm {
    /// The `..()` target of `proc` (for a replacement that extends its parent).
    pub fn parent_of(&mut self, proc: ProcId) -> Option<ProcId> {
        self.parent_proc(proc)
    }

    /// Run `proc` to completion from a replacement: through the table when it is replaced too, else interpreted. A sleep is a
    /// runtime error naming the replacement (the sleeping fiber goes on later, detached, as `call_sync` does).
    pub(crate) fn nested_call<H: Host>(&mut self, host: &mut H, proc: ProcId, src: Value, usr: Value, args: Vec<Value>, from: &'static str) -> Result<Value, Trap> {
        if let Some(i) = self.repl.slot(proc) {
            return self.run_replacement(host, i, proc, src, usr, Args::positional(args));
        }
        self.nested_dm(host, proc, src, usr, args, from)
    }

    /// Interpret `proc` to completion (never through the table).
    fn nested_dm<H: Host>(&mut self, host: &mut H, proc: ProcId, src: Value, usr: Value, args: Vec<Value>, from: &'static str) -> Result<Value, Trap> {
        let mut fiber = self.spawn_call(host, proc, src, usr, args);
        self.nest += 1;
        let r = loop {
            let out = self.run(host, &mut fiber, crate::sched::DEFAULT_SLICE);
            let spawned = fiber.take_spawned();
            self.detached.extend(spawned);
            match out {
                Ok(Outcome::Done(v)) => break Ok(v),
                Ok(Outcome::Yield) => {}
                Ok(Outcome::Sleep(d)) => {
                    self.detached.push((d.max(0.0), std::mem::take(&mut fiber)));
                    break Err(Trap::Runtime(format!("replacement {from}: {} slept (a replacement and what it calls may not sleep)", self.proc_label(proc))));
                }
                Err(e) => break Err(Trap::Runtime(e.message)),
            }
        };
        self.nest -= 1;
        r
    }

    /// The positional arguments of the DM call `args` stands for: gaps a named argument left take the constant default, as
    /// `bind_args` fills them.
    fn dm_args(&mut self, proc: ProcId, args: &Args) -> Vec<Value> {
        let image = self.image.clone();
        let params = &image.procs[proc.index()].params;
        let last = (0..args.vals.len()).rev().find(|&k| args.given(k)).map_or(0, |k| k + 1);
        let mut dm_args = Vec::with_capacity(last);
        for k in 0..last {
            if args.given(k) {
                dm_args.push(args.vals[k].clone());
            } else {
                dm_args.push(params.get(k).map(|p| self.const_value(&p.default)).unwrap_or(Value::Null));
            }
        }
        dm_args
    }

    /// Bind a call's arguments for a replacement: as `bind_args`, but missing parameters stay null and [`Args::given`] says which
    /// were passed.
    fn bind_for_replacement(&mut self, proc: ProcId, a: crate::calls::CallArgs) -> Result<Args, Trap> {
        let mut out = Args::positional(a.pos);
        if a.named.is_empty() {
            return Ok(out);
        }
        let image = self.image.clone();
        let params = &image.procs[proc.index()].params;
        for (name, v) in a.named {
            let Some(i) = params.iter().position(|p| image.string(p.name) == name.as_slice()) else {
                return Err(Trap::Runtime(format!("bad arg name '{}'", String::from_utf8_lossy(&name))));
            };
            if out.vals.len() <= i {
                out.vals.resize(i + 1, Value::Null);
            }
            out.vals[i] = v;
            if i < 64 {
                out.given |= 1 << i;
            }
        }
        Ok(out)
    }

    /// The hook of `Vm::enter`: run replacement `i` for a call whose result is pushed, with no frame.
    #[cold]
    #[inline(never)]
    pub(crate) fn enter_replaced<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, i: u32, proc: ProcId, src: Value, args: crate::calls::CallArgs) -> Result<(), Trap> {
        let usr = fib.frames.last().map(|f| f.usr.clone()).unwrap_or(Value::Null);
        let args = self.bind_for_replacement(proc, args)?;
        let r = self.run_replacement(host, i, proc, src, usr, args);
        let tries = fib.frames.iter().any(crate::vm::Frame::has_tries);
        let caller = fib.frames.last().map_or(u32::MAX, |f| f.proc.index() as u32);
        let v = self.settle_replacement(host, proc, caller, tries, r)?;
        fib.stack.push(v);
        Ok(())
    }

    /// The hook of `Vm::call_sync`: a host callback of a replaced proc.
    #[cold]
    #[inline(never)]
    pub(crate) fn call_sync_replaced<H: Host>(&mut self, host: &mut H, i: u32, proc: ProcId, src: Value, args: Vec<Value>) -> Result<Value, crate::vm::VmError> {
        self.nest += 1;
        let r = self.run_replacement(host, i, proc, src, Value::Null, Args::positional(args));
        self.nest -= 1;
        self.settle_replacement(host, proc, u32::MAX, false, r).map_err(|t| crate::vm::VmError {
            message: match t {
                Trap::Runtime(m) => m,
                Trap::Throw(_) => "a replacement threw".into(),
                Trap::Unimplemented(op) => format!("opcode {op:#x} is not implemented"),
                Trap::Fatal(e) => e.message,
                Trap::Resume(_) | Trap::Cancel => "a replacement's native body stopped".into(),
            },
            proc: Some(proc),
            pc: 0,
            unimplemented: None,
        })
    }

    /// A replacement's error ends the replaced call as a DM runtime error in its body would: counted at the proc (pc 0), logged,
    /// the caller goes on with null. With a `try` in the fiber it goes on to the caller's site and unwinds there.
    fn settle_replacement<H: Host>(&mut self, host: &mut H, proc: ProcId, caller: u32, tries: bool, r: Result<Value, Trap>) -> Result<Value, Trap> {
        match r {
            Ok(v) => Ok(v),
            Err(e @ Trap::Unimplemented(_)) => Err(e),
            Err(e) if tries => Err(e),
            Err(e) => {
                let msg = match e {
                    Trap::Runtime(m) => m,
                    _ => String::new(),
                };
                if std::env::var_os("BVM_ERR_TRACE").is_some() {
                    eprintln!("[bvm-err] {msg} in replacement of {}", self.proc_label(proc));
                }
                *self.counters.errors.entry((proc.index() as u32, 0, caller, msg.clone())).or_insert(0) += 1;
                host.report_error(&msg);
                Ok(Value::Null)
            }
        }
    }

    /// Run replacement `i`: trace, profile, verify.
    pub(crate) fn run_replacement<H: Host>(&mut self, host: &mut H, i: u32, proc: ProcId, src: Value, usr: Value, args: Args) -> Result<Value, Trap> {
        if self.census_at == Some(proc) && self.errors_at_census.is_none() {
            self.errors_at_census = Some(self.counters.errors.clone());
        }
        if self.profile {
            *self.counters.proc_calls.entry(proc.0).or_insert(0) += 1;
        }
        let (rep, fields, calls, types, procs, globals) = {
            let inst = &mut self.repl.installed[i as usize];
            inst.calls_made += 1;
            (inst.rep, inst.fields.clone(), inst.calls.clone(), inst.types.clone(), inst.procs.clone(), inst.globals.clone())
        };
        if let Some(pat) = self.repl.trace.as_ref() {
            if rep.name.contains(pat.as_str()) || rep.proc.contains(pat.as_str()) {
                let shown: Vec<String> = args.vals.iter().map(|v| self.show(host, v)).collect();
                eprintln!("[replace-call] {} ({}) src {} args {:?} given {:#b}", rep.name, rep.proc, self.show(host, &src), shown, args.given);
            }
        }
        let started = self.profile.then(std::time::Instant::now);
        let verify = self.repl.verify && rep.kind == Kind::Pure;
        let r = {
            let mut ctx = Ctx { vm: self, host, usr: usr.clone() };
            let mut n = Native { ops: &mut ctx, fields: &fields, calls: &calls, types: &types, procs: &procs, globals: &globals, name: rep.name, proc, index: i };
            (rep.run)(&mut n, &src, &usr, &args)
        };
        if let Some(t) = started {
            self.repl.installed[i as usize].nanos += t.elapsed().as_nanos() as u64;
        }
        if let (true, Ok(got)) = (verify, &r) {
            self.verify_pure(host, i, proc, &src, &usr, &args, got)?;
        }
        if let (Some(pat), Ok(v)) = (self.repl.trace.as_ref(), &r) {
            if rep.name.contains(pat.as_str()) || rep.proc.contains(pat.as_str()) {
                eprintln!("[replace-ret] {} -> {}", rep.name, self.show(host, v));
            }
        }
        r
    }

    fn show<H: Host>(&self, host: &H, v: &Value) -> String {
        match v {
            Value::Obj(o) => match host.type_of(*o) {
                Some(t) => format!("{}#{}", String::from_utf8_lossy(self.image.string(self.image.types[t.index()].path)), o.0),
                None => format!("obj#{}", o.0),
            },
            Value::Str(t) => format!("{:?}", String::from_utf8_lossy(&t[..t.len().min(40)])),
            Value::Num(n) => format!("{n}"),
            Value::List(l) => format!("list#{}", l.0),
            Value::Type { ty, .. } => String::from_utf8_lossy(self.image.string(self.image.types[ty.index()].path)).into_owned(),
            other => other.kind_name().to_string(),
        }
    }

    /// `BWORLD_REPLACE_VERIFY=1`, a `Pure` replacement: interpret the DM body with the same arguments and compare deeply; the DM
    /// run must write nothing (objects, globals, the lists the arguments reach).
    #[allow(clippy::too_many_arguments)]
    fn verify_pure<H: Host>(&mut self, host: &mut H, i: u32, proc: ProcId, src: &Value, usr: &Value, args: &Args, got: &Value) -> Result<(), Trap> {
        let name = self.repl.installed[i as usize].rep.name;
        let dm_args = self.dm_args(proc, args);
        let mut reach: Vec<Value> = vec![src.clone()];
        reach.extend(dm_args.iter().cloned());
        let before = snapshot(host.lists(), &reach);
        let heap = host.heap_generation();
        let globals = self.globals_gen;
        let dm = self.nested_dm(host, proc, src.clone(), usr.clone(), dm_args, name)?;
        self.repl.installed[i as usize].verified += 1;
        let after = snapshot(host.lists(), &reach);
        let mut fail = None;
        if !deep_eq(host.lists(), got, &dm, 0) {
            fail = Some(format!("results differ: rust {} | dm {}", render(self, host, got), render(self, host, &dm)));
        } else if host.heap_generation() != heap {
            fail = Some("the DM body changed an object (heap generation moved): not pure".into());
        } else if self.globals_gen != globals {
            fail = Some("the DM body wrote a global: not pure".into());
        } else if before != after {
            fail = Some("the DM body changed a list its arguments reach: not pure".into());
        }
        if let Some(why) = fail {
            self.repl.verify_failures += 1;
            eprintln!("[replace-verify] {name} ({}): {why}", self.proc_label(proc));
            return Err(Trap::Runtime(format!("replace verify: {name}: {why}")));
        }
        Ok(())
    }

    /// Per installed replacement: (name, proc path, calls, ns, verified). The ns are counted under `BVM_PROFILE=1` only (they
    /// include the time of DM the replacement called or fell through to).
    pub fn replacement_profile(&self) -> Vec<(&'static str, &'static str, u64, u64, u64)> {
        self.repl.installed.iter().map(|r| (r.rep.name, r.rep.proc, r.calls_made, r.nanos, r.verified)).collect()
    }

    /// Per installed replacement: (name, calls that fell through to the DM body).
    pub fn replacement_fallbacks(&self) -> Vec<(&'static str, u64)> {
        self.repl.installed.iter().map(|r| (r.rep.name, r.fallbacks)).collect()
    }

    /// Turn the pure verify on or off (`BWORLD_REPLACE_VERIFY` sets it at install; tests set it here).
    pub fn set_replacement_verify(&mut self, on: bool) {
        self.repl.verify = on;
    }

    pub fn replacement_verify_failures(&self) -> u64 {
        self.repl.verify_failures
    }

    /// Install `table` against this image (see the module notes); `lock` is the text of `replacements.lock`. Selection, trace and
    /// verify come from the environment. Call once, before running anything.
    pub fn install_replacements(&mut self, table: &'static [Replacement], lock: &str) -> InstallReport {
        let select = select_from_env();
        self.install_with(table, lock, &select)
    }

    /// As [`Vm::install_replacements`] with only `names` selected (tests).
    pub fn install_replacements_named(&mut self, table: &'static [Replacement], lock: &str, names: &[&str]) -> InstallReport {
        let select = Select::Names(names.iter().map(|s| s.to_string()).collect());
        self.install_with(table, lock, &select)
    }

    fn install_with(&mut self, table: &'static [Replacement], lock: &str, select: &Select) -> InstallReport {
        let mut report = InstallReport::default();
        self.repl.trace = std::env::var("BWORLD_REPLACE_TRACE").ok().filter(|s| !s.is_empty());
        self.repl.verify = std::env::var("BWORLD_REPLACE_VERIFY").is_ok_and(|v| v == "1");
        let locked = parse_lock(lock);
        let image = self.image.clone();
        self.repl.unit_test_build = build_variant(&image) == "test";
        let index = ProcIndex::new(&image);
        for rep in table {
            let chosen = match select {
                Select::All => true,
                Select::None => false,
                Select::Names(n) => n.iter().any(|x| x == rep.name),
            };
            if !chosen {
                report.skipped.push(rep.name.to_string());
                continue;
            }
            match self.install_one(&image, &index, rep, &locked) {
                Ok(()) => report.installed.push(rep.name.to_string()),
                Err(Problem::Stale(lines)) => report.stale.extend(lines),
                Err(Problem::Refused(why)) => report.refused.push(format!("replace: refused {}: {why}", rep.name)),
            }
        }
        if let Select::Names(names) = select {
            for n in names {
                if !table.iter().any(|r| r.name == n) {
                    report.refused.push(format!("replace: refused {n}: BWORLD_REPLACE names no such replacement"));
                }
            }
        }
        report
    }

    fn install_one(&mut self, image: &ProgramImage, index: &ProcIndex, rep: &'static Replacement, locked: &[LockEntry]) -> Result<(), Problem> {
        let proc = index.find(rep.proc).ok_or_else(|| Problem::Stale(vec![format!("replace: stale {}: proc not in the image", rep.proc)]))?;
        // The lock.
        let Some(entry) = locked.iter().find(|e| e.name == rep.name) else {
            return Err(Problem::Stale(vec![format!("replace: stale {}: no lock entry for {} (run `replacements --update`)", rep.proc, rep.name)]));
        };
        // Each covered body is checked against its hash in the build being loaded (`build_variant`): one lock holds on every build.
        let build = build_variant(image);
        let mut stale = Vec::new();
        if entry.proc != rep.proc {
            stale.push(format!("replace: stale {}: the lock names {}", rep.proc, entry.proc));
        }
        let mut defs = Vec::new();
        for path in std::iter::once(rep.proc).chain(rep.covers.iter().copied()) {
            let Some(l) = entry.def_for(path, build) else {
                stale.push(format!("replace: stale {}: {path} is not in the lock for the {build} build", rep.proc));
                continue;
            };
            let found = index.find(path);
            match (found, l.hash) {
                (None, None) => continue, // not compiled into this build, and the lock says so
                (None, Some(_)) => {
                    stale.push(format!("replace: stale {}: covered proc {path} not in the image", rep.proc));
                    continue;
                }
                (Some(_), None) => {
                    stale.push(format!("replace: stale {path}: in the image, but the lock says the {build} build has no such body"));
                    continue;
                }
                (Some(p), Some(want)) => {
                    if fnv(listing(image, index, p).as_bytes()) != want {
                        stale.push(format!("replace: stale {path}: body changed ({build} build)"));
                    }
                    let now = sealed_set(image, index, p);
                    if now != l.sealed {
                        let added: Vec<&String> = now.iter().filter(|x| !l.sealed.contains(x)).collect();
                        let gone: Vec<&String> = l.sealed.iter().filter(|x| !now.contains(x)).collect();
                        for a in added {
                            stale.push(format!("replace: stale {path}: override added at {a}"));
                        }
                        for g in gone {
                            stale.push(format!("replace: stale {path}: override removed at {g}"));
                        }
                    }
                    defs.push((path, p));
                }
            }
        }
        let locked_paths = entry.paths();
        if locked_paths.len() != 1 + rep.covers.len() {
            stale.push(format!("replace: stale {}: the lock covers {} definitions, the replacement {}", rep.proc, locked_paths.len(), 1 + rep.covers.len()));
        }
        if !stale.is_empty() {
            return Err(Problem::Stale(stale));
        }
        // No covered body may sleep.
        for (path, p) in &defs {
            if let Some(op) = sleeping_op(image, *p) {
                return Err(Problem::Refused(format!("{path} contains {op} (a replacement may not sleep)")));
            }
        }
        // Fields: resolved now, each with its own cache entry; a write of a tracked var needs its setter covered.
        let mut fields = Vec::with_capacity(rep.fields.len());
        for f in rep.fields {
            let ty = self.type_by_path(f.ty.as_bytes()).ok_or_else(|| Problem::Refused(format!("field {}.{}: no type {}", f.ty, f.var, f.ty)))?;
            let name = self.find_str(f.var.as_bytes()).ok_or_else(|| Problem::Refused(format!("field {}.{}: no such name in the image", f.ty, f.var)))?;
            if !declares(image, self, ty, name) {
                return Err(Problem::Refused(format!("field {}.{}: not declared on {} or its parents", f.ty, f.var, f.ty)));
            }
            // A var the covered DM body itself writes raw (no setter) is written raw by the Rust too: the same write.
            if f.write && !defs.iter().any(|(_, p)| writes_raw(&listing(image, index, *p), f.var)) {
                let setter = format!("set_{}", f.var);
                for s in setters(image, self, ty, setter.as_bytes()) {
                    let sp = index.ident(s);
                    if !defs.iter().any(|(_, p)| *p == s) {
                        return Err(Problem::Refused(format!("writes {}.{} but its setter {sp} is not covered (call it through Native::call)", f.ty, f.var)));
                    }
                }
            }
            let site = self.field_ic.len() as u32;
            self.field_ic.push(crate::fieldic::IcEntry::default());
            fields.push(Field { name, site });
        }
        let mut calls = Vec::with_capacity(rep.calls.len());
        for c in rep.calls {
            let id = self.proc_name_id(c.as_bytes()).ok_or_else(|| Problem::Refused(format!("calls {c}: no proc of that name in the image")))?;
            calls.push(id);
        }
        let mut types = Vec::with_capacity(rep.types.len());
        for t in rep.types {
            types.push(self.type_by_path(t.as_bytes()).ok_or_else(|| Problem::Refused(format!("type {t}: not in the image")))?);
        }
        let mut procs = Vec::with_capacity(rep.procs.len());
        for p in rep.procs {
            procs.push(index.find(p).ok_or_else(|| Problem::Refused(format!("proc {p}: not in the image")))?);
        }
        let mut globals = Vec::with_capacity(rep.globals.len());
        for g in rep.globals {
            let id = self.find_str(g.as_bytes()).ok_or_else(|| Problem::Refused(format!("global {g}: no such name in the image")))?;
            // Two globals of one name (two types' `var/static` of the same name) would make the name name either: refused.
            if image.globals.iter().filter(|x| x.name == id).count() > 1 {
                return Err(Problem::Refused(format!("global {g}: more than one global has that name")));
            }
            globals.push(*self.global_names.get(&id).ok_or_else(|| Problem::Refused(format!("global {g}: no such global")))?);
        }
        if self.repl.by_proc.iter().any(|&x| x != NONE) && self.repl.slot(proc).is_some() {
            return Err(Problem::Refused(format!("{} is already replaced", rep.proc)));
        }
        if self.repl.by_proc.len() < image.procs.len() {
            self.repl.by_proc.resize(image.procs.len(), NONE);
        }
        let k = self.repl.installed.len() as u32;
        self.repl.installed.push(Installed { rep, fields: fields.into(), calls: calls.into(), types: types.into(), procs: procs.into(), globals: globals.into(), calls_made: 0, nanos: 0, verified: 0, fallbacks: 0 });
        self.repl.by_proc[proc.index()] = k;
        Ok(())
    }
}

enum Problem {
    Stale(Vec<String>),
    Refused(String),
}

/// Does `ty` or a parent declare `name` (or is it a built-in var of the type record)?
fn declares(image: &ProgramImage, vm: &Vm, ty: TypeId, name: StrId) -> bool {
    vm.type_chain(ty).iter().any(|t| {
        let d = &image.types[t.index()];
        d.var_decls.iter().any(|v| v.name == name) || d.var_defaults.iter().any(|(n, _)| *n == name) || d.builtin_overrides.iter().any(|(n, _)| *n == name)
    }) || matches!(image.string(name), b"name" | b"desc" | b"icon" | b"icon_state" | b"loc" | b"x" | b"y" | b"z" | b"dir" | b"type" | b"tag" | b"layer" | b"density" | b"opacity" | b"contents" | b"appearance" | b"luminosity" | b"color" | b"alpha" | b"plane" | b"invisibility" | b"pixel_x" | b"pixel_y")
}

/// Whether a body's listing writes `var` by name without a setter: a `SetVar`, augmented assignment, `Inc` or `Dec` whose
/// operand is the variable `var` of some object (`."var"`).
fn writes_raw(listing: &str, var: &str) -> bool {
    let operand = format!(".\"{var}\"");
    listing.lines().any(|l| {
        let mut words = l.split_whitespace();
        let (Some(_pc), Some(op)) = (words.next(), words.next()) else { return false };
        (op == "SetVar" || op.starts_with("Aug") || op == "Inc" || op == "Dec") && l.contains(&operand)
    })
}

/// The definitions named `name` (a proc) on `ty`'s chain and in its subtree: the generated `set_<var>` setters a write must go
/// through.
fn setters(image: &ProgramImage, vm: &Vm, ty: TypeId, name: &[u8]) -> Vec<ProcId> {
    let spaced: Vec<u8> = name.iter().map(|&c| if c == b'_' { b' ' } else { c }).collect();
    let mut out = Vec::new();
    for (i, t) in image.types.iter().enumerate() {
        let tid = TypeId(i as u32);
        if !(vm.is_subtype(tid, ty) || vm.is_subtype(ty, tid)) {
            continue;
        }
        for p in &t.procs {
            let d = &image.procs[p.index()];
            if d.name.is_some_and(|n| image.string(n) == name || image.string(n) == spaced.as_slice()) {
                out.push(*p);
            }
        }
    }
    out
}

/// The first opcode in `proc`'s body that can sleep or start a thread: the interpreter's `Yield` and `Spawn` rows and the
/// prompt built-ins.
fn sleeping_op(image: &ProgramImage, proc: ProcId) -> Option<&'static str> {
    for insn in &image.procs[proc.index()].code {
        if let Some(row) = crate::ops::lookup(insn.opcode) {
            if matches!(row.flow, crate::ops::Flow::Yield | crate::ops::Flow::Spawn) || matches!(row.name, "Input" | "InputColor" | "PromptCheck" | "Alert" | "WinGet" | "WinExists") {
                return Some(row.name);
            }
        }
    }
    None
}

/// Proc identities by path: `path`, or `path#k` when the image lists the path more than once.
pub struct ProcIndex {
    by_path: std::collections::HashMap<Vec<u8>, Vec<ProcId>>,
    ident: Vec<String>,
}

impl ProcIndex {
    pub fn new(image: &ProgramImage) -> ProcIndex {
        let mut by_path: std::collections::HashMap<Vec<u8>, Vec<ProcId>> = Default::default();
        for (i, d) in image.procs.iter().enumerate() {
            let key = match d.path {
                Some(p) => image.string(p).to_vec(),
                None => format!("<unnamed {}>", generated_key(image, ProcId(i as u32))).into_bytes(),
            };
            by_path.entry(key).or_default().push(ProcId(i as u32));
        }
        let mut ident = vec![String::new(); image.procs.len()];
        for (path, ps) in &by_path {
            let p = String::from_utf8_lossy(path).into_owned();
            for (k, id) in ps.iter().enumerate() {
                ident[id.index()] = if ps.len() == 1 { p.clone() } else { format!("{p}#{k}") };
            }
        }
        ProcIndex { by_path, ident }
    }

    /// `path` or `path#k`.
    pub fn find(&self, spec: &str) -> Option<ProcId> {
        let (path, k) = match spec.rsplit_once('#') {
            Some((p, k)) if k.parse::<usize>().is_ok() => (p, Some(k.parse::<usize>().unwrap_or(0))),
            _ => (spec, None),
        };
        let ps = self.by_path.get(path.as_bytes())?;
        match k {
            None if ps.len() == 1 => Some(ps[0]),
            None => None,
            Some(k) => ps.get(k).copied(),
        }
    }

    pub fn ident(&self, p: ProcId) -> &str {
        &self.ident[p.index()]
    }
}

/// A generated proc (an initializer) has no path: it is named by its owner.
fn generated_key(image: &ProgramImage, p: ProcId) -> String {
    match image.procs[p.index()].owner {
        ProcOwner::Type(t) => format!("of {}", String::from_utf8_lossy(image.string(image.types[t.index()].path))),
        other => format!("{other:?}"),
    }
}

/// The canonical listing of `proc`'s compiled body that the lock hashes: parameters (names, constant defaults), the number of
/// locals, then one line per instruction, every identity resolved to content (strings by bytes, procs and types by path, globals
/// by name, constants by value); source file and line markers are left out, and the instructions are numbered (branch targets
/// too) as if they had never been there: a build compiled with line markers (the unit-test build) and one without (production)
/// list one body the same, so one lock holds on both.
pub fn listing(image: &ProgramImage, index: &ProcIndex, proc: ProcId) -> String {
    use std::fmt::Write;
    let d = &image.procs[proc.index()];
    let is_marker = |opcode| matches!(crate::ops::lookup(opcode).map(|r| r.name), Some("DbgLine" | "DbgFile"));
    // pc -> its number among the instructions that are not markers (a marker takes the number of the instruction after it).
    let mut renum = Vec::with_capacity(d.code.len() + 1);
    let mut n = 0u32;
    for insn in d.code.iter() {
        renum.push(n);
        if !is_marker(insn.opcode) {
            n += 1;
        }
    }
    renum.push(n);
    let at = |t: u32| renum.get(t as usize).copied().unwrap_or(n);
    let mut out = String::new();
    let _ = writeln!(out, "proc {}", index.ident(proc));
    for p in &d.params {
        let _ = writeln!(out, "  param {} = {}", esc(image.string(p.name)), konst(image, index, &p.default));
    }
    for l in &d.locals {
        let _ = writeln!(out, "  local {} = {}", esc(image.string(l.name)), konst(image, index, &l.default));
    }
    for (pc, insn) in d.code.iter().enumerate() {
        let name = crate::ops::lookup(insn.opcode).map(|r| r.name).unwrap_or("?");
        if matches!(name, "DbgLine" | "DbgFile") {
            continue;
        }
        let _ = write!(out, "  {} {name}", renum[pc]);
        for o in &insn.operands {
            out.push(' ');
            operand(&mut out, image, index, o, &at);
        }
        out.push('\n');
    }
    out
}

/// The definitions of `proc`'s name in the subtree of its owner type (the owner's own included), by identity, sorted. Dispatch
/// from below reaches the replaced body unless one of these intervenes; a change in the set makes the lock stale.
pub fn sealed_set(image: &ProgramImage, index: &ProcIndex, proc: ProcId) -> Vec<String> {
    let d = &image.procs[proc.index()];
    let ProcOwner::Type(owner) = d.owner else {
        return Vec::new();
    };
    let Some(name) = d.name else { return Vec::new() };
    let mut pre = vec![false; image.types.len()];
    // The subtree of `owner`: a type is in it when a parent link reaches `owner`.
    for (i, _) in image.types.iter().enumerate() {
        let mut cur = Some(TypeId(i as u32));
        let mut guard = 0;
        while let Some(t) = cur {
            if t == owner {
                pre[i] = true;
                break;
            }
            cur = image.types[t.index()].parent;
            guard += 1;
            if guard > 1024 {
                break;
            }
        }
    }
    let mut out = Vec::new();
    for (i, t) in image.types.iter().enumerate() {
        if !pre[i] {
            continue;
        }
        for p in t.procs.iter().chain(t.verbs.iter()) {
            if image.procs[p.index()].name == Some(name) {
                out.push(index.ident(*p).to_string());
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

fn esc(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len() + 2);
    s.push('"');
    for &c in b {
        match c {
            b'"' => s.push_str("\\\""),
            b'\\' => s.push_str("\\\\"),
            0x20..=0x7e => s.push(c as char),
            _ => s.push_str(&format!("\\x{c:02x}")),
        }
    }
    s.push('"');
    s
}

fn type_path(image: &ProgramImage, t: TypeId) -> String {
    image.types.get(t.index()).map_or_else(|| format!("type?{}", t.0), |d| String::from_utf8_lossy(image.string(d.path)).into_owned())
}

fn konst(image: &ProgramImage, index: &ProcIndex, c: &Const) -> String {
    match c {
        Const::Null => "null".into(),
        Const::Number(bits) => format!("n{bits:08x}"),
        Const::Str(s) => esc(image.string(*s)),
        Const::Resource(r) => match image.resources.get(r.index()) {
            Some(d) => match d.path {
                Some(p) => format!("res {}", esc(image.string(p))),
                None => format!("res #{}:{}", d.id, d.kind),
            },
            None => format!("res?{}", r.0),
        },
        Const::Type { tag, ty } => format!("type {tag} {}", type_path(image, *ty)),
        Const::Primitive(t) => format!("prim {t}"),
        Const::Proc(p) => format!("proc {}", index.ident(*p)),
        Const::Instance(i) => match image.instances.get(i.index()) {
            Some(r) => format!("inst {} {} {}", r.kind, type_path(image, r.ty), r.init.map_or_else(|| "-".to_string(), |p| fnv_hex(listing(image, index, p).as_bytes()))),
            None => format!("inst?{}", i.0),
        },
        Const::Hidden(_) => "hidden".into(),
        Const::GlobalVars(w) => format!("globalvars {w}"),
    }
}

fn value(image: &ProgramImage, index: &ProcIndex, v: &ImgValue) -> String {
    konst(image, index, &v.constant)
}

fn var(out: &mut String, image: &ProgramImage, index: &ProcIndex, v: &VarRef) {
    use std::fmt::Write;
    let _ = match v {
        VarRef::Field(s) => write!(out, ".{}", esc(image.string(*s))),
        VarRef::Usr => write!(out, "usr"),
        VarRef::Src => write!(out, "src"),
        VarRef::Args => write!(out, "args"),
        VarRef::Dot => write!(out, "dot"),
        VarRef::Cache => write!(out, "cache"),
        VarRef::CacheKey => write!(out, "cachekey"),
        VarRef::CacheIndex => write!(out, "cacheindex"),
        VarRef::World => write!(out, "world"),
        VarRef::Caller => write!(out, "caller"),
        VarRef::Callee => write!(out, "callee"),
        VarRef::Null => write!(out, "nullref"),
        VarRef::Arg(n) => write!(out, "arg{n}"),
        VarRef::Local(n) => write!(out, "local{n}"),
        VarRef::Global(g) => match image.globals.get(g.index()) {
            Some(d) => write!(out, "global {}", esc(image.string(d.name))),
            None => write!(out, "global?{}", g.0),
        },
        VarRef::SetCache(a, b) => {
            out.push('(');
            var(out, image, index, a);
            out.push_str(" -> ");
            var(out, image, index, b);
            write!(out, ")")
        }
        VarRef::Initial(a) => {
            out.push_str("initial(");
            var(out, image, index, a);
            write!(out, ")")
        }
        VarRef::IsSaved(a) => {
            out.push_str("issaved(");
            var(out, image, index, a);
            write!(out, ")")
        }
        VarRef::DynamicProc(s) => write!(out, "dproc {}", esc(image.string(*s))),
        VarRef::DynamicVerb(s) => write!(out, "dverb {}", esc(image.string(*s))),
        VarRef::StaticProc(p) => write!(out, "sproc {}", index.ident(*p)),
        VarRef::StaticVerb(p) => write!(out, "sverb {}", index.ident(*p)),
    };
}

/// One operand; `at` renumbers a branch target (see [`listing`]).
fn operand(out: &mut String, image: &ProgramImage, index: &ProcIndex, o: &Operand, at: &dyn Fn(u32) -> u32) {
    use std::fmt::Write;
    let _ = match o {
        Operand::Word(w) => write!(out, "w{w}"),
        Operand::Str(s) => write!(out, "s{}", esc(image.string(*s))),
        Operand::Proc(p) => write!(out, "p[{}]", index.ident(*p)),
        Operand::Target(t) => write!(out, "@{}", at(*t)),
        Operand::Value(v) => write!(out, "v[{}]", value(image, index, v)),
        Operand::Var(v) => {
            out.push('{');
            var(out, image, index, v);
            write!(out, "}}")
        }
        Operand::Switch { cases, default } => {
            out.push_str("switch[");
            for (v, t) in cases {
                let _ = write!(out, "{}=>@{},", value(image, index, v), at(*t));
            }
            write!(out, "else @{}]", at(*default))
        }
        Operand::PickSwitch { cases, default } => {
            let cases: Vec<(u32, u32)> = cases.iter().map(|(p, t)| (*p, at(*t))).collect();
            write!(out, "pickswitch{cases:?} else @{}", at(*default))
        }
        Operand::RangeSwitch { ranges, exact, default } => {
            out.push_str("rangeswitch[");
            for (a, b, t) in ranges {
                let _ = write!(out, "{}..{}=>@{},", value(image, index, a), value(image, index, b), at(*t));
            }
            for (v, t) in exact {
                let _ = write!(out, "{}=>@{},", value(image, index, v), at(*t));
            }
            write!(out, "else @{}]", at(*default))
        }
        Operand::PickProb(t) => {
            let t: Vec<u32> = t.iter().map(|x| at(*x)).collect();
            write!(out, "pickprob{t:?}")
        }
    };
}

/// FNV-1a, 64 bits (no dependency).
pub fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn fnv_hex(bytes: &[u8]) -> String {
    format!("{:016x}", fnv(bytes))
}

/// One replacement's entry in the lock.
#[derive(Debug, Default)]
pub struct LockEntry {
    pub name: String,
    pub proc: String,
    pub defs: Vec<LockDef>,
}

#[derive(Debug, Default)]
pub struct LockDef {
    pub path: String,
    /// The build this line holds for (`body@production ...`); `None`: every build.
    pub build: Option<String>,
    /// `None`: the body is not compiled into that build (`body@production <path> -`).
    pub hash: Option<u64>,
    pub sealed: Vec<String>,
}

impl LockEntry {
    /// The line that holds for `path` in a build of kind `build`: its own (`body@<build>`), else the one for every build.
    pub fn def_for(&self, path: &str, build: &str) -> Option<&LockDef> {
        self.defs.iter().find(|d| d.path == path && d.build.as_deref() == Some(build)).or_else(|| self.defs.iter().find(|d| d.path == path && d.build.is_none()))
    }

    /// The covered definitions the entry names, once each.
    pub fn paths(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for d in &self.defs {
            if !out.contains(&d.path.as_str()) {
                out.push(&d.path);
            }
        }
        out
    }
}

/// The kind of build an image is: `test` when it compiles the unit tests (`UNIT_TESTS`: the type `/datum/unit_test` exists),
/// else `production`. A body that `#ifdef UNIT_TESTS` code changes compiles differently in the two, and the lock holds each
/// build's hash (`body@test`, `body@production`) for it.
pub fn build_variant(image: &ProgramImage) -> &'static str {
    if image.types.iter().any(|t| image.string(t.path) == b"/datum/unit_test") {
        "test"
    } else {
        "production"
    }
}

/// The lock file:
/// ```text
/// replacement <name> <proc>
///   body <path> <hash>                    the same body in every build
///   sealed <path> = <ident>, <ident>
///   body@<build> <path> <hash>            a body that differs between builds (`#ifdef UNIT_TESTS`): one line per build
///   body@<build> <path> -                 not compiled into that build
///   sealed@<build> <path> = <ident>, ...
/// ```
/// `#` starts a comment line.
pub fn parse_lock(text: &str) -> Vec<LockEntry> {
    let mut out: Vec<LockEntry> = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if let Some(rest) = t.strip_prefix("replacement ") {
            let (name, proc) = rest.split_once(' ').unwrap_or((rest, ""));
            out.push(LockEntry { name: name.to_string(), proc: proc.trim().to_string(), defs: Vec::new() });
            continue;
        }
        let Some((head, rest)) = t.split_once(' ') else { continue };
        let (word, build) = match head.split_once('@') {
            Some((w, b)) => (w, Some(b.to_string())),
            None => (head, None),
        };
        let Some(e) = out.last_mut() else { continue };
        match word {
            "body" => {
                if let Some((path, h)) = rest.rsplit_once(' ') {
                    let hash = if h == "-" { None } else { Some(u64::from_str_radix(h, 16).unwrap_or(0)) };
                    e.defs.push(LockDef { path: path.to_string(), build, hash, sealed: Vec::new() });
                }
            }
            "sealed" => {
                if let Some((path, set)) = rest.split_once(" = ") {
                    if let Some(d) = e.defs.iter_mut().find(|d| d.path == path && d.build == build) {
                        d.sealed = set.split(", ").map(str::trim).filter(|s| !s.is_empty() && *s != "-").map(str::to_string).collect();
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// The lock text for `table` against `images` (one of each build: the unit-test build and production), and the body listings it
/// hashes (`(file name, listing)`, kept beside the lock so `--update` can show what changed). A body that lists the same in every
/// image is one `body` line; one that differs (or is missing from a build) gets a `body@<build>` line per build. An entry whose
/// proc is missing from an image, or two images of one build, is an error.
pub fn render_lock(images: &[&ProgramImage], table: &[Replacement]) -> Result<(String, Vec<(String, String)>), String> {
    let builds: Vec<&'static str> = images.iter().map(|i| build_variant(i)).collect();
    for (i, b) in builds.iter().enumerate() {
        if builds[..i].contains(b) {
            return Err(format!("two {b} images: give one image of each build"));
        }
    }
    let indexes: Vec<ProcIndex> = images.iter().map(|i| ProcIndex::new(i)).collect();
    let mut out = String::from(
        "# The replacement lock (runtime/docs/replacements.md): each replacement's covered DM bodies (hash of the canonical listing)\n\
         # and the overrides of each in its owner's subtree, per build where a body differs between builds (`body@test`,\n\
         # `body@production`). Written by `replacements <test image> <production image> --update` only after the Rust was brought in\n\
         # line with the DM of both; a mismatch at load leaves the DM running and prints `replace: stale`.\n",
    );
    let mut listings = Vec::new();
    for rep in table {
        out.push_str(&format!("replacement {} {}\n", rep.name, rep.proc));
        let mut body = String::new();
        for path in std::iter::once(&rep.proc).chain(rep.covers.iter()) {
            // Per image: the listing and the sealed set, or None when the build does not compile the body.
            let mut per: Vec<Option<(String, Vec<String>)>> = Vec::new();
            for (image, index) in images.iter().zip(indexes.iter()) {
                per.push(index.find(path).map(|p| (listing(image, index, p), sealed_set(image, index, p))));
            }
            if path == &rep.proc && per.iter().any(Option::is_none) {
                return Err(format!("{}: proc {path} not in every image", rep.name));
            }
            if per.iter().all(Option::is_none) {
                return Err(format!("{}: proc {path} not in the image", rep.name));
            }
            let same = per.iter().all(|x| x == &per[0]);
            for (k, at) in per.iter().enumerate() {
                if same && k > 0 {
                    break;
                }
                let tag = if same { String::new() } else { format!("@{}", builds[k]) };
                match at {
                    Some((l, sealed)) => {
                        out.push_str(&format!("  body{tag} {path} {:016x}\n", fnv(l.as_bytes())));
                        out.push_str(&format!("  sealed{tag} {path} = {}\n", if sealed.is_empty() { "-".to_string() } else { sealed.join(", ") }));
                        if !same {
                            body.push_str(&format!("# {} build\n", builds[k]));
                        }
                        body.push_str(l);
                        body.push_str(&format!("  sealed = {}\n", sealed.join(", ")));
                    }
                    None => {
                        out.push_str(&format!("  body{tag} {path} -\n"));
                        body.push_str(&format!("# {} build: no {path}\n", builds[k]));
                    }
                }
            }
        }
        listings.push((format!("{}.txt", rep.name), body));
    }
    Ok((out, listings))
}

/// Values of the lists reachable from `roots` (depth 4, at most 100 000 items), to tell whether a run changed them.
fn snapshot(lists: &ListStore, roots: &[Value]) -> Vec<(u32, Vec<String>)> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut stack: Vec<(ListId, u32)> = roots.iter().filter_map(|v| if let Value::List(l) = v { Some((*l, 0)) } else { None }).collect();
    let mut items = 0usize;
    while let Some((l, depth)) = stack.pop() {
        if !seen.insert(l.0) || items > 100_000 {
            continue;
        }
        let Some(list) = lists.get(l) else {
            out.push((l.0, vec!["<freed>".into()]));
            continue;
        };
        let mut row = Vec::with_capacity(list.items.len());
        for (k, v) in list.items.iter().enumerate() {
            items += 1;
            row.push(format!("{v:?}"));
            if let Some(a) = &list.assoc {
                row.push(format!("={:?}", a[k]));
                if let (Value::List(x), true) = (&a[k], depth < 4) {
                    stack.push((*x, depth + 1));
                }
            }
            if let (Value::List(x), true) = (v, depth < 4) {
                stack.push((*x, depth + 1));
            }
        }
        out.push((l.0, row));
    }
    out.sort_by_key(|r| r.0);
    out
}

/// Deep equality for verify: lists by content and order (associated values too), objects by identity, numbers by bits.
pub(crate) fn deep_eq(lists: &ListStore, a: &Value, b: &Value, depth: u32) -> bool {
    match (a, b) {
        (Value::List(x), Value::List(y)) => {
            if x == y {
                return true;
            }
            if depth > 16 {
                return false;
            }
            let (Some(lx), Some(ly)) = (lists.get(*x), lists.get(*y)) else { return false };
            if lx.items.len() != ly.items.len() || lx.assoc.is_some() != ly.assoc.is_some() || lx.alist != ly.alist {
                return false;
            }
            for k in 0..lx.items.len() {
                if !deep_eq(lists, &lx.items[k], &ly.items[k], depth + 1) {
                    return false;
                }
                if let (Some(ax), Some(ay)) = (&lx.assoc, &ly.assoc) {
                    if !deep_eq(lists, &ax[k], &ay[k], depth + 1) {
                        return false;
                    }
                }
            }
            true
        }
        (Value::Num(x), Value::Num(y)) => x.to_bits() == y.to_bits() || (x.is_nan() && y.is_nan()),
        (Value::Str(x), Value::Str(y)) => x == y,
        (Value::Obj(x), Value::Obj(y)) => x == y,
        (Value::Null, Value::Null) | (Value::GlobalVars, Value::GlobalVars) => true,
        (Value::Type { ty: x, .. }, Value::Type { ty: y, .. }) => x == y,
        (Value::Prim(x), Value::Prim(y)) => x == y,
        (Value::Proc(x), Value::Proc(y)) => x == y,
        (Value::Res(x), Value::Res(y)) => x == y,
        (Value::Inst(x), Value::Inst(y)) => x == y,
        (Value::Hidden(x), Value::Hidden(y)) => x == y,
        _ => false,
    }
}

fn render<H: Host>(vm: &Vm, host: &mut H, v: &Value) -> String {
    fn go<H: Host>(vm: &Vm, host: &mut H, v: &Value, depth: u32, out: &mut String) {
        match v {
            Value::List(l) if depth < 3 => {
                let Some(list) = host.lists().get(*l).cloned() else {
                    out.push_str("<freed list>");
                    return;
                };
                out.push_str("list(");
                for (k, x) in list.items.iter().enumerate().take(20) {
                    if k > 0 {
                        out.push_str(", ");
                    }
                    go(vm, host, x, depth + 1, out);
                    if let Some(a) = &list.assoc {
                        out.push_str(" = ");
                        go(vm, host, &a[k], depth + 1, out);
                    }
                }
                if list.items.len() > 20 {
                    out.push_str(&format!(", ... {} items", list.items.len()));
                }
                out.push(')');
            }
            other => out.push_str(&vm.show(host, other)),
        }
    }
    let mut s = String::new();
    go(vm, host, v, 0, &mut s);
    s
}

/// A line diff of two listings (`-` removed, `+` added), by the longest common subsequence; for `--update`.
pub fn line_diff(old: &str, new: &str) -> String {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    let (n, m) = (a.len(), b.len());
    if n * m > 25_000_000 {
        return format!("  (listings too long to diff: {n} and {m} lines)\n");
    }
    let mut lcs = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[i][j] = if a[i] == b[j] { lcs[i + 1][j + 1] + 1 } else { lcs[i + 1][j].max(lcs[i][j + 1]) };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut out = String::new();
    while i < n || j < m {
        if i < n && j < m && a[i] == b[j] {
            i += 1;
            j += 1;
        } else if j < m && (i == n || lcs[i][j + 1] >= lcs[i + 1][j]) {
            out.push_str(&format!("+{}\n", b[j]));
            j += 1;
        } else {
            out.push_str(&format!("-{}\n", a[i]));
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod lock_tests {
    use super::parse_lock;

    #[test]
    fn a_body_per_build_and_a_body_missing_from_one() {
        let lock = parse_lock(
            "replacement k /proc/k\n  body /proc/k 00000000000000aa\n  sealed /proc/k = -\n  body@test /proc/guard 00000000000000bb\n  sealed@test /proc/guard = /proc/guard\n  body@production /proc/guard -\n",
        );
        let e = &lock[0];
        assert_eq!(e.paths(), vec!["/proc/k", "/proc/guard"]);
        assert_eq!(e.def_for("/proc/k", "production").and_then(|d| d.hash), Some(0xaa), "a plain line holds in every build");
        assert_eq!(e.def_for("/proc/guard", "test").and_then(|d| d.hash), Some(0xbb));
        assert_eq!(e.def_for("/proc/guard", "test").map(|d| d.sealed.clone()), Some(vec!["/proc/guard".to_string()]));
        assert!(e.def_for("/proc/guard", "production").is_some_and(|d| d.hash.is_none()), "`-`: not compiled into that build");
    }
}
