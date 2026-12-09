//! Variable accessors: locals, arguments, globals, fields and the receiver
//! Cache register.
//!
//! A variable operand is a chain. `SetCache(a, b)` evaluates `a`, makes its
//! value the Cache register, then evaluates `b` against it; a bare `Field(x)`
//! reads or writes `x` of whatever the Cache register holds (initially `src`).
//! The register persists across instructions.

use rustydream_image::{StrId, TypeId, VarRef};

use crate::host::{Host, Name};
use crate::ids::{ListId, ObjId};
use crate::value::Value;
use crate::vm::{Fiber, Trap, Vm};

/// A resolved storage location.
#[derive(Clone, Debug)]
pub(crate) enum Place {
    Local(usize),
    Arg(usize),
    Global(usize),
    Dot,
    Src,
    Usr,
    /// `o.name`, and the site's field-cache key (`fieldic.rs`; 0: no site).
    Field(ObjId, StrId, usize),
    ListLen(ListId),
    Elem(ListId, Value),
    CacheReg,
    KeyReg,
    Discard,
}

impl Vm {
    fn name_of(&self, id: StrId) -> Vec<u8> {
        self.image.string(id).to_vec()
    }

    /// The global an object's variable `name` is, when the type chain declares it `var/global` (`GLOB.station_account`, `GLOB.vars[...]`).
    pub(crate) fn static_slot<H: Host>(&self, host: &mut H, o: ObjId, name: StrId) -> Option<usize> {
        if !self.static_decl_names.get(name.index()).copied().unwrap_or(false) {
            return None;
        }
        let ty = host.type_of(o)?;
        // Answered once per (type, name): `GLOB.x` is a `var/global` of /datum/controller/global_vars, so every GLOB read came
        // here and scanned the type chain's declarations (thousands on that type) and allocated the chain.
        if let Some(hit) = self.static_slot_cache.borrow().get(&(ty, name)) {
            return *hit;
        }
        let declared = self.type_chain(ty).into_iter().any(|t| self.image.types[t.index()].var_decls.iter().any(|d| d.name == name && d.flags & 1 != 0));
        let slot = if declared { self.global_names.get(&name).copied() } else { None };
        self.static_slot_cache.borrow_mut().insert((ty, name), slot);
        slot
    }

    /// The initial value of var `name` on type `ty`: `initial(T.x)` and a plain read `T.x` of a type path (DreamDaemon reads the
    /// prototype; host corpus `type_path_var_read`).
    /// What `initial()` reads for a default constant: a default built at creation (`= list()`, `= new /x`) is not null, not a
    /// list and not the instance's value (host corpus `initial_of_built_default`; ownership.dm tells an eager list from a lazy one
    /// with `isnull(initial(holder.vars[var_name]))`).
    fn initial_const(&mut self, c: &rustydream_image::Const) -> Value {
        match c {
            rustydream_image::Const::Hidden(i) => Value::Hidden(*i),
            other => self.const_value(other),
        }
    }

    fn type_var_initial<H: Host>(&mut self, host: &mut H, ty: TypeId, name: StrId) -> Value {
        for t in self.type_chain(ty) {
            let def = &self.image.types[t.index()];
            // A type that sets a variable twice (`display_name = "a"` then `display_name = "b"`, or two blocks of one path) has
            // both in its list: the last one is the default, as DreamDaemon reads it (host corpus `initial_duplicate_override`).
            let hit = def.var_defaults.iter().rev().find(|(n, _)| *n == name).map(|(_, c)| *c);
            if let Some(c) = hit {
                return self.initial_const(&c);
            }
            // The declaring type's own default (`var/x = 3`), when no subtype overrides it.
            let decl = def.var_decls.iter().find(|d| d.name == name).map(|d| d.default);
            if let Some(c) = decl {
                return self.initial_const(&c);
            }
        }
        // A builtin the type record carries (`name`, `desc`, `icon`, ...): the host's type table has it.
        let text = self.name_of(name);
        host.type_initial(ty, Name { id: name, text: &text }).unwrap_or(Value::Null)
    }

    pub(crate) fn read_field<H: Host>(&mut self, host: &mut H, recv: &Value, name: StrId) -> Result<Value, Trap> {
        // The name borrowed from the image (an `Arc` clone), not copied: this runs for every `x.y` read.
        let image = self.image.clone();
        let text: &[u8] = image.string(name);
        match recv {
            Value::Obj(o) if text == b"parent_type" => match host.type_of(*o).and_then(|t| self.image.types[t.index()].parent) {
                Some(p) => Ok(Value::Type { tag: 0x20, ty: p }),
                None => Ok(Value::Null),
            },
            Value::Obj(o) => {
                // The `/regex` variables the interpreter keeps (only looked up when a regex exists: this was a hash lookup on every read).
                if !self.regexes.is_empty() {
                    if let Some(v) = self.regex_get(*o, text) {
                        return Ok(v);
                    }
                }
                if text == b"vars" {
                    return Ok(self.object_vars(host, *o));
                }
                if let Some(i) = self.static_slot(host, *o, name) {
                    return Ok(self.globals[i].clone());
                }
                host.get_var(*o, Name { id: name, text }).map_err(Trap::Runtime)
            }
            Value::List(l) => match text {
                b"len" => {
                    let n = host.lists().get(*l).map(|x| x.len()).unwrap_or(0);
                    Ok(Value::Num(n as f32))
                }
                b"type" => Ok(Value::Prim(40)),
                _ => Err(Trap::Runtime(format!("list has no var {}", String::from_utf8_lossy(text)))),
            },
            Value::Type { tag, ty } if text == b"parent_type" => match self.image.types[ty.index()].parent {
                Some(p) => Ok(Value::Type { tag: *tag, ty: p }),
                None => Ok(Value::Null),
            },
            // `T.vars` of a type path is null on DreamDaemon (and `initial(T.vars[x])` with it: variant_initial).
            Value::Type { .. } if text == b"vars" => Ok(Value::Null),
            Value::Type { ty, .. } => Ok(self.type_var_initial(host, *ty, name)),
            // A proc path read through a typed var (`var/procpath/P = /mob/verb/x; P.category`): the verb settings the proc record
            // carries (host corpus `proc_path_settings`).
            Value::Proc(p) => {
                let def = &self.image.procs[p.index()];
                let s = match text {
                    // `hidden` reads null on DreamDaemon whatever `set hidden` says; `invisibility` is the verb's level (host corpus
                    // `proc_path_hidden`).
                    b"hidden" => return Ok(Value::Null),
                    b"invisibility" => return Ok(Value::Num(def.flags_extended.map_or(0.0, |(_, inv)| f32::from(inv)))),
                    b"name" => def.name,
                    b"desc" => def.desc,
                    b"category" => def.category,
                    _ => return Err(Trap::Runtime(format!("Cannot read {}.{}", self.src_text(host, recv), String::from_utf8_lossy(text)))),
                };
                Ok(s.map_or(Value::Null, |s| Value::bytes(self.image.string(s))))
            }
            Value::Null => Err(Trap::Runtime(format!(
                "Cannot read null.{}",
                String::from_utf8_lossy(text)
            ))),
            other => {
                let r = self.src_text(host, other);
                Err(Trap::Runtime(format!("Cannot read {}.{}", r, String::from_utf8_lossy(text))))
            }
        }
    }

    /// `callee` / `caller`: a `/callee` object describing frame `idx` of the fiber (null below the first frame), its `caller` the frame under it.
    fn callee_object<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, idx: isize) -> Result<Value, Trap> {
        if idx < 0 {
            return Ok(Value::Null);
        }
        let Some(ty) = self.type_by_path(b"/callee") else { return Err(Trap::Runtime("the program has no /callee type".into())) };
        let obj = host.new_object(ty).map_err(Trap::Runtime)?;
        let (proc, pc, src, usr, args) = {
            let f = &fib.frames[idx as usize];
            (f.proc, f.pc, f.src.clone(), f.usr.clone(), f.args[..f.passed.min(f.args.len())].to_vec())
        };
        // The nearest debug markers before the running instruction give the source line (0x85 line, 0x84 file).
        let (mut file, mut line) = (None, None);
        for insn in self.image.procs[proc.index()].code[..pc.min(self.image.procs[proc.index()].code.len())].iter().rev() {
            match (insn.opcode, insn.operands.first()) {
                (0x85, Some(rustydream_image::Operand::Word(l))) if line.is_none() => line = Some(*l),
                (0x84, Some(rustydream_image::Operand::Str(f))) => {
                    file = Some(*f);
                    break;
                }
                _ => {}
            }
        }
        let name = self.image.procs[proc.index()].name.map(|n| self.image.string(n).iter().map(|c| if *c == b' ' { b'_' } else { *c }).collect::<Vec<u8>>()).unwrap_or_default();
        let args_list = host.lists().alloc_items(args);
        let caller = self.callee_object(host, fib, idx - 1)?;
        let file_v = file.map_or(Value::Null, |f| Value::Str(self.str_value(f)));
        let pairs: Vec<(&[u8], Value)> = vec![
            (b"proc", Value::bytes(&name)),
            (b"file", file_v),
            (b"line", line.map_or(Value::Null, |l| Value::Num(l as f32))),
            (b"src", src),
            (b"usr", usr),
            (b"args", Value::List(args_list)),
            (b"caller", caller),
        ];
        for (n, v) in pairs {
            let id = self.find_str(n).ok_or_else(|| Trap::Runtime(format!("callee: the program has no string `{}`", String::from_utf8_lossy(n))))?;
            host.set_var(obj, crate::host::Name { id, text: n }, v).map_err(Trap::Runtime)?;
        }
        Ok(Value::Obj(obj))
    }

    pub(crate) fn args_list<H: Host>(&mut self, host: &mut H, fib: &mut Fiber) -> Value {
        let f = Vm::frame(fib);
        if let Some(l) = f.args_list {
            return Value::List(l);
        }
        let items = f.args[..f.passed.min(f.args.len())].to_vec();
        let id = host.lists().alloc_items(items);
        // The frame holds its `args` list (a frame place: not counted while the fiber runs, let go with the frame).
        Vm::frame(fib).args_list = Some(id);
        Value::List(id)
    }

    pub(crate) fn read_var<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, var: &VarRef) -> Result<Value, Trap> {
        let v = self.read_var_raw(host, fib, var)?;
        Ok(Vm::live(host, v))
    }

    fn read_var_raw<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, var: &VarRef) -> Result<Value, Trap> {
        match var {
            VarRef::Local(i) => Ok(Vm::frame(fib).locals.get(*i as usize).cloned().unwrap_or(Value::Null)),
            VarRef::Arg(i) => Ok(Vm::frame(fib).args.get(*i as usize).cloned().unwrap_or(Value::Null)),
            VarRef::Global(g) => Ok(self.globals.get(g.index()).cloned().unwrap_or(Value::Null)),
            VarRef::Dot => Ok(Vm::frame(fib).dot.clone()),
            VarRef::Src => Ok(Vm::frame(fib).src.clone()),
            VarRef::Usr => Ok(Vm::frame(fib).usr.clone()),
            VarRef::World => Ok(Value::Obj(host.world())),
            VarRef::Null => Ok(Value::Null),
            VarRef::Args => Ok(self.args_list(host, fib)),
            VarRef::Cache => Ok(Vm::frame(fib).cache.clone()),
            VarRef::CacheKey => Ok(Vm::frame(fib).cache_key.clone()),
            VarRef::CacheIndex => {
                let f = Vm::frame(fib);
                let (c, k) = (f.cache.clone(), f.cache_key.clone());
                self.index_value(host, &c, &k)
            }
            VarRef::Field(name) => {
                if let Value::Obj(o) = Vm::frame(fib).cache {
                    return self.read_obj_field(host, o, *name, crate::fieldic::site_key(var));
                }
                let recv = Vm::frame(fib).cache.clone();
                self.read_field(host, &recv, *name)
            }
            VarRef::SetCache(a, b) => {
                let v = self.read_var(host, fib, a)?;
                self.set_cache(host, fib, v);
                self.read_var(host, fib, b)
            }
            VarRef::Initial(inner) => self.read_initial(host, fib, inner),
            VarRef::Callee => {
                let n = fib.frames.len();
                self.callee_object(host, fib, n as isize - 1)
            }
            VarRef::Caller => {
                let n = fib.frames.len();
                self.callee_object(host, fib, n as isize - 2)
            }
            VarRef::IsSaved(inner) => self.read_issaved(host, fib, inner),
            VarRef::DynamicProc(_) | VarRef::DynamicVerb(_) | VarRef::StaticProc(_) | VarRef::StaticVerb(_) => {
                Err(Trap::Runtime("this variable operand cannot be read as a value".into()))
            }
        }
    }

    /// `issaved(x)`: false for `global`, `const` and `tmp` declarations and for the builtin vars
    /// BYOND never writes to a savefile; true for any other variable.
    fn read_issaved<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, inner: &VarRef) -> Result<Value, Trap> {
        match inner {
            VarRef::SetCache(a, b) => {
                let v = self.read_var(host, fib, a)?;
                self.set_cache(host, fib, v);
                self.read_issaved(host, fib, b)
            }
            VarRef::CacheIndex => {
                let f = Vm::frame(fib);
                let (cache, key) = (f.cache.clone(), f.cache_key.clone());
                let (Value::List(l), Value::Str(name)) = (cache, key) else { return Ok(Value::Num(0.0)) };
                let Some(o) = host.lists().get(l).and_then(|x| x.vars_of) else { return Ok(Value::Num(0.0)) };
                Ok(Value::bool(self.var_is_saved(host, o, &name)))
            }
            VarRef::Field(name) => {
                let text = self.name_of(*name);
                match Vm::frame(fib).cache.clone() {
                    Value::Obj(o) => Ok(Value::bool(self.var_is_saved(host, o, &text))),
                    _ => Ok(Value::Num(0.0)),
                }
            }
            _ => Ok(Value::Num(0.0)),
        }
    }

    fn var_is_saved<H: Host>(&mut self, host: &mut H, o: ObjId, name: &[u8]) -> bool {
        if let (Some(ty), Some(id)) = (host.type_of(o), self.find_str(name)) {
            for t in self.type_chain(ty) {
                if let Some(d) = self.image.types[t.index()].var_decls.iter().find(|d| d.name == id) {
                    return d.flags & 7 == 0;
                }
            }
        }
        !matches!(name, b"type" | b"parent_type" | b"vars" | b"x" | b"y" | b"z" | b"loc" | b"contents" | b"verbs" | b"overlays" | b"underlays" | b"locs" | b"client" | b"ckey")
    }

    /// `initial(x)`: the declared default of a variable.
    fn read_initial<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, inner: &VarRef) -> Result<Value, Trap> {
        match inner {
            VarRef::SetCache(a, b) => {
                let v = self.read_var(host, fib, a)?;
                self.set_cache(host, fib, v);
                self.read_initial(host, fib, b)
            }
            // `initial(D.vars[name])` (datum_signature compares each var with it): the declared default of the var the bound
            // list names. Without this the current value was read, every var looked unchanged and every signature was empty.
            VarRef::CacheIndex => {
                let f = Vm::frame(fib);
                let (cache, key) = (f.cache.clone(), f.cache_key.clone());
                // `initial(T.vars[x])` of a type path T: `T.vars` is null and DreamDaemon answers null (host corpus
                // `type_path_initial_vars_index`).
                if matches!(cache, Value::Null) {
                    return Ok(Value::Null);
                }
                let (Value::List(l), Value::Str(text)) = (&cache, &key) else {
                    return self.read_var(host, fib, inner);
                };
                let Some(o) = host.lists().get(*l).and_then(|x| x.vars_of) else {
                    return self.read_var(host, fib, inner);
                };
                let Some(name) = self.find_str(text) else {
                    return Err(Trap::Runtime(format!("undefined variable {}/var/{}", self.type_path_of(host, o), String::from_utf8_lossy(text))));
                };
                Vm::frame(fib).cache = Value::Obj(o);
                let r = self.read_initial(host, fib, &VarRef::Field(name));
                Vm::frame(fib).cache = cache;
                r
            }
            VarRef::Field(name) => {
                let recv = Vm::frame(fib).cache.clone();
                match recv {
                    Value::Obj(o) => {
                        // `initial(A.transform)` of an atom is an identity matrix, not null (light cones reset with
                        // `transform = initial(transform)`; host corpus `transform_set_null`): the host makes it.
                        if self.name_of(*name).as_slice() == b"transform" {
                            let text = self.name_of(*name);
                            return host.initial_var(o, Name { id: *name, text: &text }).map_err(Trap::Runtime);
                        }
                        if let Some(ty) = host.type_of(o) {
                            for t in self.type_chain(ty) {
                                let def = &self.image.types[t.index()];
                                // The last of a twice-set variable (see `type_var_initial`).
                                let hit = def.var_defaults.iter().rev().find(|(n, _)| n == name).map(|(_, c)| *c);
                                if let Some(c) = hit {
                                    return Ok(self.initial_const(&c));
                                }
                                let decl = def.var_decls.iter().find(|d| d.name == *name).map(|d| d.default);
                                if let Some(c) = decl {
                                    return Ok(self.initial_const(&c));
                                }
                            }
                        }
                        let text = self.name_of(*name);
                        host.initial_var(o, Name { id: *name, text: &text }).map_err(Trap::Runtime)
                    }
                    Value::Type { ty, .. } => Ok(self.type_var_initial(host, ty, *name)),
                    // `initial(P.x)` where P holds a path as text (`path = "/obj/x"`): DreamDaemon answers null, no error
                    // (host corpus `census_initial_of_text_path`).
                    Value::Str(_) => Ok(Value::Null),
                    // `initial(O.name)` where O holds an instance prototype (`/obj/x{name = "y"}`): null, not the override nor the
                    // type's default (the wiki catalogue; host corpus `initial_of_instance`).
                    Value::Inst(_) => Ok(Value::Null),
                    // `initial(p_type.piping_layer)` with `p_type` null: null, no error (pipelayer; host corpus `initial_of_null_typed`).
                    Value::Null => Ok(Value::Null),
                    other => Err(Trap::Runtime(format!("initial() of {}", other.kind_name()))),
                }
            }
            other => self.read_var(host, fib, other),
        }
    }

    pub(crate) fn place<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, var: &VarRef) -> Result<Place, Trap> {
        Ok(match var {
            VarRef::Local(i) => Place::Local(*i as usize),
            VarRef::Arg(i) => Place::Arg(*i as usize),
            VarRef::Global(g) => Place::Global(g.index()),
            VarRef::Dot => Place::Dot,
            VarRef::Src => Place::Src,
            VarRef::Usr => Place::Usr,
            VarRef::Null => Place::Discard,
            VarRef::Cache => Place::CacheReg,
            VarRef::CacheKey => Place::KeyReg,
            VarRef::CacheIndex => {
                let f = Vm::frame(fib);
                match f.cache.clone() {
                    Value::List(l) => Place::Elem(l, f.cache_key.clone()),
                    other => return Err(Trap::Runtime(format!("Cannot index {}", other.kind_name()))),
                }
            }
            VarRef::Field(name) => {
                let recv = Vm::frame(fib).cache.clone();
                match recv {
                    Value::Obj(o) => Place::Field(o, *name, crate::fieldic::site_key(var)),
                    Value::List(l) if self.image.string(*name) == b"len" => Place::ListLen(l),
                    Value::Null => {
                        return Err(Trap::Runtime(format!(
                            "Cannot modify null.{}.",
                            String::from_utf8_lossy(self.image.string(*name))
                        )))
                    }
                    // A type path names itself (`Cannot modify /obj/x.name.`, host corpus `type_path_var_read`).
                    Value::Type { ty, .. } => {
                        return Err(Trap::Runtime(format!(
                            "Cannot modify {}.{}.",
                            String::from_utf8_lossy(self.image.string(self.image.types[ty.index()].path)),
                            String::from_utf8_lossy(self.image.string(*name))
                        )))
                    }
                    other => {
                        return Err(Trap::Runtime(format!(
                            "Cannot modify {}.{}.",
                            other.kind_name(),
                            String::from_utf8_lossy(self.image.string(*name))
                        )))
                    }
                }
            }
            VarRef::SetCache(a, b) => {
                let v = self.read_var(host, fib, a)?;
                self.set_cache(host, fib, v);
                self.place(host, fib, b)?
            }
            _ => return Err(Trap::Runtime("this variable operand cannot be assigned".into())),
        })
    }

    pub(crate) fn read_place<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, place: &Place) -> Result<Value, Trap> {
        match place {
            Place::Local(i) => Ok(Vm::frame(fib).locals.get(*i).cloned().unwrap_or(Value::Null)),
            Place::Arg(i) => Ok(Vm::frame(fib).args.get(*i).cloned().unwrap_or(Value::Null)),
            Place::Global(i) => Ok(self.globals.get(*i).cloned().unwrap_or(Value::Null)),
            Place::Dot => Ok(Vm::frame(fib).dot.clone()),
            Place::Src => Ok(Vm::frame(fib).src.clone()),
            Place::Usr => Ok(Vm::frame(fib).usr.clone()),
            Place::Field(o, n, key) => self.read_obj_field(host, *o, *n, *key),
            Place::ListLen(l) => Ok(Value::Num(host.lists().get(*l).map(|x| x.len()).unwrap_or(0) as f32)),
            Place::Elem(l, k) => self.list_get(host, *l, k),
            Place::CacheReg => Ok(Vm::frame(fib).cache.clone()),
            Place::KeyReg => Ok(Vm::frame(fib).cache_key.clone()),
            Place::Discard => Ok(Value::Null),
        }
    }

    pub(crate) fn write_place<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, place: &Place, v: Value) -> Result<(), Trap> {
        match place {
            Place::Local(i) => {
                let depth = fib.frames.len();
                let f = Vm::frame(fib);
                if *i >= f.locals.len() {
                    f.locals.resize(*i + 1, Value::Null);
                }
                self.store_var(host, f, depth, false, *i, v);
            }
            Place::Arg(i) => {
                let depth = fib.frames.len();
                let f = Vm::frame(fib);
                if *i >= f.args.len() {
                    f.args.resize(*i + 1, Value::Null);
                }
                self.store_var(host, f, depth, true, *i, v);
            }
            Place::Global(i) => {
                if *i >= self.globals.len() {
                    self.globals.resize(*i + 1, Value::Null);
                }
                self.globals_gen += 1;
                infer_note!(host, crate::infercheck::Place::Global(*i as u32), &v);
                Vm::store_counted(host, &mut self.globals[*i], v);
            }
            Place::Dot => self.store_frame_place(host, fib, crate::lifetime::FramePlace::Dot, v),
            Place::Src => self.store_frame_place(host, fib, crate::lifetime::FramePlace::Src, v),
            Place::Usr => self.store_frame_place(host, fib, crate::lifetime::FramePlace::Usr, v),
            Place::Field(o, n, key) => {
                infer_note!(host, crate::infercheck::Place::Field(host.type_of(*o), *n), &v);
                let Some(v) = self.write_obj_field_fast(host, *o, *key, v) else { return Ok(()) };
                self.write_obj_field_slow(host, *o, *n, *key, crate::fieldic::index(*key), v)?;
            }
            Place::ListLen(l) => {
                let n = v.as_num().unwrap_or(0.0).max(0.0) as usize;
                let mut list = host.lists().get_mut(*l).ok_or_else(|| Trap::Runtime("bad list".into()))?;
                if n <= list.len() {
                    list.truncate(n);
                } else {
                    while list.len() < n {
                        list.push(Value::Null);
                    }
                }
            }
            Place::Elem(l, k) => self.list_put(host, *l, k, v)?,
            Place::CacheReg => self.set_cache(host, fib, v),
            Place::KeyReg => self.set_cache_key(host, fib, v),
            Place::Discard => {}
        }
        Ok(())
    }

    /// `o.name = v` by name (the field cache missed or the variable is not a plain slot), then the site's cache entry
    /// `idx` (keyed `key`) is filled for the next write.
    pub(crate) fn write_obj_field_slow<H: Host>(&mut self, host: &mut H, o: ObjId, n: StrId, key: usize, idx: usize, v: Value) -> Result<(), Trap> {
        if let Some(i) = self.static_slot(host, o, n) {
            self.globals_gen += 1;
            infer_note!(host, crate::infercheck::Place::Global(i as u32), &v);
            Vm::store_counted(host, &mut self.globals[i], v);
            return Ok(());
        }
        let image = self.image.clone();
        let text = image.string(n);
        if !self.regexes.is_empty() && self.regex_set(host, o, text, v.clone()) {
            return Ok(());
        }
        host.set_var(o, Name { id: n, text }, v).map_err(Trap::Runtime)?;
        if o == host.world() {
            self.construct_host_created(host)?;
        } else {
            self.ic_after_slow_write(host, o, n, key, idx);
        }
        Ok(())
    }

    pub(crate) fn write_var<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, var: &VarRef, v: Value) -> Result<(), Trap> {
        let place = self.place(host, fib, var)?;
        self.write_place(host, fib, &place, v)
    }

    /// `==` including the cases that need the host (object equality is identity).
    pub(crate) fn equal<H: Host>(&mut self, host: &mut H, a: &Value, b: &Value) -> Result<bool, Trap> {
        // `operator==` is not consulted: `==` on objects is identity (checked against 516.1687).
        let _ = host;
        Ok(a.dm_eq(b))
    }

    pub(crate) fn index_value<H: Host>(&mut self, host: &mut H, list: &Value, key: &Value) -> Result<Value, Trap> {
        match list {
            Value::List(l) => self.list_get(host, *l, key),
            Value::Obj(_) => match self.user_proc(host, list, b"operator[]", vec![key.clone()])? {
                Some(v) => Ok(v),
                None => match host.index_object(list, key) {
                    Some(r) => r.map_err(Trap::Runtime),
                    None => Err(Trap::Runtime(format!("Cannot index {}", list.kind_name()))),
                },
            },
            Value::Null => Err(Trap::Runtime("cannot read from list".into())),
            Value::GlobalVars => match key {
                // A name no global has is an error (host corpus `vars_global_missing`).
                Value::Str(name) => match self.find_str(name).and_then(|id| self.global_names.get(&id).copied()) {
                    Some(i) => Ok(self.globals[i].clone()),
                    None => Err(Trap::Runtime(format!("Global var {} does not exist.", String::from_utf8_lossy(name)))),
                },
                other => Err(Trap::Runtime(format!("global.vars indexed by {}", other.kind_name()))),
            },
            Value::Str(s) => match key {
                Value::Num(n) if *n >= 1.0 && (*n as usize) <= s.len() => Ok(Value::bytes(&s[*n as usize - 1..*n as usize])),
                _ => Err(Trap::Runtime("list index out of bounds".into())),
            },
            other => Err(Trap::Runtime(format!("Cannot index {}", other.kind_name()))),
        }
    }

    pub(crate) fn set_index_value<H: Host>(&mut self, host: &mut H, list: &Value, key: &Value, v: Value) -> Result<(), Trap> {
        match list {
            Value::List(l) => self.list_put(host, *l, key, v),
            Value::Null => Err(Trap::Runtime("Cannot modify null[...]".into())),
            Value::GlobalVars => match key {
                Value::Str(name) => match self.find_str(name).and_then(|id| self.global_names.get(&id).copied()) {
                    Some(i) => {
                        self.globals_gen += 1;
                        infer_note!(host, crate::infercheck::Place::Global(i as u32), &v);
                    Vm::store_counted(host, &mut self.globals[i], v);
                        Ok(())
                    }
                    None => Err(Trap::Runtime(format!("undefined global var: {}", String::from_utf8_lossy(name)))),
                },
                other => Err(Trap::Runtime(format!("global.vars indexed by {}", other.kind_name()))),
            },
            Value::Obj(_) => match self.user_proc(host, list, b"operator[]=", vec![key.clone(), v])? {
                Some(_) => Ok(()),
                None => Err(Trap::Runtime("Cannot assign into object".into())),
            },
            other => Err(Trap::Runtime(format!("Cannot assign into {}", other.kind_name()))),
        }
    }

    /// Names `obj.vars` lists: the variables the type chain declares, then the builtins.
    fn object_var_names<H: Host>(&mut self, host: &mut H, o: ObjId) -> Vec<Vec<u8>> {
        let Some(ty) = host.type_of(o) else { return Vec::new() };
        let mut ids: Vec<StrId> = Vec::new();
        for t in self.type_chain(ty) {
            for d in &self.image.types[t.index()].var_decls {
                ids.push(d.name);
            }
        }
        // DreamDaemon lists the declared variables in the order of their names in the string table (host corpus
        // `vars_names_sub` a,b,c,l: alphabetical there; `vars_atom_obj` variant,age: not alphabetical), then
        // `tag, type, parent_type, vars` (a datum), or the kind's builtin blocks the host names (an atom: `vars_atom_*`).
        ids.sort_by_key(|i| i.0);
        ids.dedup();
        let mut names: Vec<Vec<u8>> = ids.iter().map(|i| self.image.string(*i).to_vec()).collect();
        let builtins = host.builtin_var_names(o);
        let builtins = if builtins.is_empty() { [&b"tag"[..], b"type", b"parent_type", b"vars"].iter().map(|b| b.to_vec()).collect() } else { builtins };
        for b in builtins {
            if !names.contains(&b) {
                names.push(b);
            }
        }
        names
    }

    /// `obj.vars`: a list of the variable names whose text keys read and write the object. One list per object, kept while it
    /// is still bound to the object (a loop over `D.vars` reading `D.vars[name]` built a new list per read: quadratic per object);
    /// the names are built once per type.
    fn object_vars<H: Host>(&mut self, host: &mut H, o: ObjId) -> Value {
        if let Some(&l) = self.vars_lists.get(&o) {
            if host.lists().get(l).is_some_and(|x| x.vars_of == Some(o)) {
                return Value::List(l);
            }
        }
        // The names and their lookup index are built once per type: each object's list starts with the type's index, so
        // `vars[name]` reads hash at once (`look_cache_key` reads a few names of every atom's `vars`: each list used to be scanned,
        // then indexed again, per atom).
        let mut list = match host.type_of(o) {
            Some(ty) => {
                let (names, index) = match self.vars_names.get(&ty) {
                    Some(cached) => cached.clone(),
                    None => {
                        let names: Vec<Value> = self.object_var_names(host, o).iter().map(|n| Value::bytes(n)).collect();
                        let index = crate::list::DmList::index_of_items(&names);
                        let entry = (std::sync::Arc::new(names), index);
                        self.vars_names.insert(ty, entry.clone());
                        entry
                    }
                };
                match host.lists().take_vars_spare(&index) {
                    Some(spare) => spare,
                    None => crate::list::DmList::with_index(names.as_ref().clone(), &index),
                }
            }
            None => crate::list::DmList::from_items(self.object_var_names(host, o).iter().map(|n| Value::bytes(n)).collect()),
        };
        list.vars_of = Some(o);
        let l = host.lists().alloc(list);
        // The list holds its object (`ListStore::alloc` counts `vars_of`); the map here is only a cache of it.
        self.vars_lists.insert(o, l);
        Value::List(l)
    }

    /// `o.vars[name]` without making the list (the fused read, `Fast::SrcVarsGet`): the same answer as [`Vm::list_get_raw`] on
    /// `o`'s `vars` list. `None`: the name is not text, so the caller takes the list path.
    pub(crate) fn vars_get_fused<H: Host>(&mut self, host: &mut H, o: ObjId, key: &Value) -> Option<Result<Value, Trap>> {
        let Value::Str(name) = key else { return None };
        let known = match host.type_of(o) {
            Some(ty) => {
                if !self.vars_names.contains_key(&ty) {
                    let names: Vec<Value> = self.object_var_names(host, o).iter().map(|n| Value::bytes(n)).collect();
                    let index = crate::list::DmList::index_of_items(&names);
                    self.vars_names.insert(ty, (std::sync::Arc::new(names), index));
                }
                self.vars_names.get(&ty).is_some_and(|(_, index)| index.contains(key))
            }
            None => true,
        };
        Some(match (known, self.find_str(name)) {
            (true, Some(id)) => self.read_field(host, &Value::Obj(o), id),
            _ => Err(Trap::Runtime(format!("undefined variable {}/var/{}", self.type_path_of(host, o), String::from_utf8_lossy(name)))),
        })
    }

    fn type_path_of<H: Host>(&self, host: &mut H, o: ObjId) -> String {
        match host.type_of(o) {
            Some(t) => String::from_utf8_lossy(self.image.string(self.image.types[t.index()].path)).into_owned(),
            None => "world".into(),
        }
    }

    /// `L[key]`, where a list bound to an object (`obj.vars`) reads the object's variable.
    pub(crate) fn list_get<H: Host>(&mut self, host: &mut H, l: ListId, key: &Value) -> Result<Value, Trap> {
        let v = self.list_get_raw(host, l, key)?;
        Ok(Vm::live(host, v))
    }

    fn list_get_raw<H: Host>(&mut self, host: &mut H, l: ListId, key: &Value) -> Result<Value, Trap> {
        let bound = host.lists().get(l).and_then(|x| x.vars_of);
        match (bound, key) {
            (Some(o), Value::Str(name)) => {
                let known = host.lists().get(l).is_some_and(|x| x.position(key).is_some());
                let id = self.find_str(name);
                match (known || host.type_of(o).is_none(), id) {
                    (true, Some(id)) => self.read_field(host, &Value::Obj(o), id),
                    _ => Err(Trap::Runtime(format!("undefined variable {}/var/{}", self.type_path_of(host, o), String::from_utf8_lossy(name)))),
                }
            }
            (Some(_), Value::Num(n)) => {
                let i = *n as i64;
                let item = if i >= 1 { host.lists().get(l).and_then(|x| x.items.get(i as usize - 1).cloned()) } else { None };
                item.ok_or_else(|| Trap::Runtime("list index out of bounds".into()))
            }
            _ => host.lists().index(l, key).map_err(Trap::Runtime),
        }
    }

    /// `L[key] = v`, where a list bound to an object writes the object's variable.
    pub(crate) fn list_put<H: Host>(&mut self, host: &mut H, l: ListId, key: &Value, v: Value) -> Result<(), Trap> {
        let bound = host.lists().get(l).and_then(|x| x.vars_of);
        match (bound, key) {
            (Some(o), Value::Str(name)) => {
                let known = host.lists().get(l).is_some_and(|x| x.position(key).is_some());
                match (known, self.find_str(name)) {
                    (true, Some(id)) => {
                        infer_note!(host, crate::infercheck::Place::Field(host.type_of(o), id), &v);
                        if let Some(i) = self.static_slot(host, o, id) {
                            self.globals_gen += 1;
                    Vm::store_counted(host, &mut self.globals[i], v);
                            return Ok(());
                        }
                        if self.regex_set(host, o, name, v.clone()) {
                            return Ok(());
                        }
                        host.set_var(o, Name { id, text: name }, v).map_err(Trap::Runtime)
                    }
                    _ => Err(Trap::Runtime(format!("Undefined variable {}/var/{}", self.type_path_of(host, o), String::from_utf8_lossy(name)))),
                }
            }
            (Some(_), _) => Err(Trap::Runtime("list index out of bounds".into())),
            _ => host.lists().set_index(l, key, v).map_err(Trap::Runtime),
        }
    }
}
