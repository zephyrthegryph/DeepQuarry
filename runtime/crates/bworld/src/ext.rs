//! `load_ext` / `call_ext` / `call_lib`: rust-g in process and the verdigris binds over this world.
//!
//! A handle is `load_ext(library, function)`; the value is its index plus one. rust-g is called with text
//! arguments (`rustydream-natives-rustg`). Verdigris binds run over [`VgHost`], an implementation of
//! `vg_host::Host` for the world store. Re-entering DM from a bind (`call`, `call_global`) needs the interpreter, which
//! a `Host` method does not have: `Host::builtin_vm` hands the interpreter to these functions, and the bind host reads
//! globals and runs DM procs through it. The error report (`byondapi_stack_trace`) is recorded under a gap name and answers null as BYOND does.

use std::cell::RefCell;

use rustydream_bvm::{ObjId, Value, Vm};
use vg_host::{Host, HostError, HostType, HostValue};

use crate::world::World;

type Res<T> = Result<T, HostError>;

fn herr(m: impl Into<String>) -> HostError {
    HostError::Host(m.into())
}

fn text_of(v: &Value) -> String {
    match v {
        Value::Str(s) => String::from_utf8_lossy(s).into_owned(),
        Value::Num(n) => rustydream_natives_rustg::dm_number_text(f64::from(*n)),
        Value::Null => String::new(),
        other => format!("[{}]", other.kind_name()),
    }
}

impl World {
    /// `load_ext(lib, func)`.
    pub fn ext_load(&mut self, lib: &Value, func: &Value) -> Value {
        let (l, f) = (text_of(lib), text_of(func));
        if l.contains("verdigris") {
            // Referencing the table links the binds into the process.
            let _ = rustydream_natives_verdigris::registered_binds().len();
        }
        self.ext_handles.push((l, f));
        Value::Num(self.ext_handles.len() as f32)
    }

    /// `call_ext(handle)(args)`.
    pub fn ext_call(&mut self, vm: &mut Vm, handle: &Value, args: &[Value]) -> Result<Value, String> {
        let h = match handle {
            Value::Num(n) if *n >= 1.0 => *n as usize,
            _ => return Err("call_ext on a value that is not a load_ext handle".into()),
        };
        let (lib, func) = self.ext_handles.get(h - 1).cloned().ok_or("call_ext on an unknown handle")?;
        self.ext_dispatch(vm, &lib, &func, args)
    }

    /// `call(lib, func)(args)`.
    pub fn lib_call(&mut self, vm: &mut Vm, lib: &Value, func: &Value, args: &[Value]) -> Result<Value, String> {
        let (l, f) = (text_of(lib), text_of(func));
        self.ext_dispatch(vm, &l, &f, args)
    }

    fn ext_dispatch(&mut self, vm: &mut Vm, lib: &str, func: &str, args: &[Value]) -> Result<Value, String> {
        if lib.contains("rust_g") {
            let texts: Vec<String> = args.iter().map(text_of).collect();
            self.gap(format!("note: rust-g call {func}"));
            return match rustydream_natives_rustg::call(func, &texts) {
                Ok(s) => Ok(Value::text(&s)),
                Err(e) => Err(format!("{e}")),
            };
        }
        if lib.contains("verdigris") {
            let name = func.strip_prefix("byond:").unwrap_or(func).to_string();
            let Some(bind) = vg_host::binds().find(|b| b.symbol == name) else {
                self.gap(format!("verdigris: no bind {name}"));
                return Err(format!("verdigris has no bind `{name}`"));
            };
            let call = bind.call;
            let host = VgHost { world: RefCell::new(self), vm: RefCell::new(vm) };
            let mut values = Vec::with_capacity(args.len());
            for a in args {
                values.push(host.to_host(a).map_err(|e| format!("verdigris {name}: {e}"))?);
            }
            let out = vg_host::with_host(&host, || call(&mut values)).map_err(|e| format!("verdigris {name}: {e:?}"))?;
            let res = host.to_value(out).map_err(|e| format!("verdigris {name}: result: {e}"));
            return res;
        }
        self.gap(format!("ext library {lib} has no native"));
        Err(format!("no native library `{lib}` (function `{func}`)"))
    }
}

/// `vg_host::Host` over the world store.
pub struct VgHost<'a> {
    world: RefCell<&'a mut World>,
    /// The interpreter that made the call: globals live in it, and a bind that calls DM code runs it there.
    vm: RefCell<&'a mut Vm>,
}

impl VgHost<'_> {
    fn intern(&self, text: &[u8]) -> u32 {
        let mut w = self.world.borrow_mut();
        let key: rustydream_bvm::Text = text.into();
        if let Some(id) = w.vg_string_ids.get(&key) {
            return *id;
        }
        let id = w.vg_strings.len() as u32;
        w.vg_strings.push(key.clone());
        w.vg_string_ids.insert(key, id);
        id
    }

    fn cell_of(w: &World, o: ObjId) -> Option<u32> {
        let [x, y, z] = w.coords(o)?;
        let [dx, dy, _] = w.dims;
        Some((u32::from(x) - 1) + (u32::from(y) - 1) * u32::from(dx) + (u32::from(z) - 1) * u32::from(dx) * u32::from(dy))
    }

    fn to_host(&self, v: &Value) -> Res<HostValue> {
        Ok(match v {
            Value::Null => HostValue::null(),
            Value::Num(n) => HostValue::new_num(*n),
            Value::Str(s) => HostValue::from_raw(HostType::String as u8, self.intern(s)),
            Value::List(l) => HostValue::from_raw(HostType::List as u8, l.0),
            Value::Obj(o) => {
                let w = self.world.borrow();
                let r = w.roots;
                if w.is_type(*o, r.turf) {
                    let cell = Self::cell_of(&w, *o).ok_or_else(|| herr("a turf with no position"))?;
                    HostValue::new_ref(HostType::Turf, cell)
                } else if w.is_type(*o, r.mob) {
                    HostValue::new_ref(HostType::Mob, o.0)
                } else if w.is_type(*o, r.obj) {
                    HostValue::new_ref(HostType::Obj, o.0)
                } else if w.is_type(*o, r.area) {
                    HostValue::new_ref(HostType::Area, o.0)
                } else {
                    HostValue::new_ref(HostType::Datum, o.0)
                }
            }
            other => return Err(herr(format!("a {} cannot be passed to a verdigris bind", other.kind_name()))),
        })
    }

    fn to_value(&self, h: HostValue) -> Res<Value> {
        let kind = h.get_type();
        Ok(if h.is_null() {
            Value::Null
        } else if h.is_num() {
            Value::Num(h.get_number()?)
        } else if h.is_str() {
            let id = h.get_strid()?;
            let w = self.world.borrow();
            Value::Str(w.vg_strings.get(id as usize).cloned().ok_or_else(|| herr(format!("unknown string id {id}")))?)
        } else if h.is_list() {
            Value::List(rustydream_bvm::ListId(h.raw_bits()))
        } else if kind == HostType::Turf as u8 {
            let cell = h.get_ref()?;
            let w = self.world.borrow();
            let [dx, dy, dz] = w.dims.map(u32::from);
            let layer = dx * dy;
            if layer == 0 || cell / layer >= dz {
                return Err(herr(format!("turf cell {cell} lies outside the grid")));
            }
            let (x, y, z) = ((cell % layer) % dx + 1, (cell % layer) / dx + 1, cell / layer + 1);
            Value::Obj(w.turf_at(x as i32, y as i32, z as i32).ok_or_else(|| herr(format!("no turf at {x},{y},{z}")))?)
        } else if kind == HostType::World as u8 {
            return Err(herr("a bind returned the global object, which has no value here"));
        } else {
            Value::Obj(ObjId(h.get_ref()?))
        })
    }

    fn key_name(&self, name: &str) -> (rustydream_image::StrId, Vec<u8>) {
        let id = self.world.borrow_mut().names.intern(name.as_bytes());
        (id, name.as_bytes().to_vec())
    }
}

impl Host for VgHost<'_> {
    fn str_new(&self, text: &[u8]) -> Res<u32> {
        Ok(self.intern(text))
    }
    fn str_get(&self, id: u32) -> Res<String> {
        let w = self.world.borrow();
        w.vg_strings.get(id as usize).map(|s| String::from_utf8_lossy(s).into_owned()).ok_or_else(|| herr(format!("unknown string id {id}")))
    }
    fn list_new(&self) -> Res<HostValue> {
        let id = self.world.borrow_mut().lists.alloc_items(Vec::new());
        Ok(HostValue::from_raw(HostType::List as u8, id.0))
    }
    fn list_len(&self, list: HostValue) -> Res<usize> {
        let w = self.world.borrow();
        w.lists.get(rustydream_bvm::ListId(list.raw_bits())).map(|l| l.len()).ok_or(HostError::NotAList(list))
    }
    fn list_read(&self, list: HostValue, key: HostValue) -> Res<HostValue> {
        let k = self.to_value(key)?;
        let v = self.world.borrow().lists.index(rustydream_bvm::ListId(list.raw_bits()), &k).map_err(herr)?;
        self.to_host(&v)
    }
    fn list_write(&self, list: HostValue, key: HostValue, value: HostValue) -> Res<()> {
        let (k, v) = (self.to_value(key)?, self.to_value(value)?);
        self.world.borrow_mut().lists.set_index(rustydream_bvm::ListId(list.raw_bits()), &k, v).map_err(herr)
    }
    fn list_set(&self, list: HostValue, values: &[HostValue]) -> Res<()> {
        let vals = values.iter().map(|v| self.to_value(*v)).collect::<Res<Vec<_>>>()?;
        let mut w = self.world.borrow_mut();
        let l = w.lists.get_mut(rustydream_bvm::ListId(list.raw_bits())).ok_or(HostError::NotAList(list))?;
        l.items = vals;
        l.assoc = None;
        Ok(())
    }
    fn list_values(&self, list: HostValue) -> Res<Vec<HostValue>> {
        let items = {
            let w = self.world.borrow();
            w.lists.get(rustydream_bvm::ListId(list.raw_bits())).ok_or(HostError::NotAList(list))?.items.clone()
        };
        items.iter().map(|v| self.to_host(v)).collect()
    }
    fn var_read(&self, obj: HostValue, name: &str) -> Res<HostValue> {
        if obj.get_type() == HostType::World as u8 {
            let v = self.vm.borrow().global_get(name.as_bytes());
            return match v {
                Some(v) => self.to_host(&v),
                None => Err(herr(format!("couldn't read global {name}: the program has no such global"))),
            };
        }
        let o = match self.to_value(obj)? {
            Value::Obj(o) => o,
            _ => return Err(HostError::NotARef(obj)),
        };
        let (id, text) = self.key_name(name);
        let v = rustydream_bvm::Host::get_var(&mut **self.world.borrow_mut(), o, rustydream_bvm::Name { id, text: &text }).map_err(herr)?;
        self.to_host(&v)
    }
    fn var_write(&self, obj: HostValue, name: &str, value: HostValue) -> Res<()> {
        if obj.get_type() == HostType::World as u8 {
            let v = self.to_value(value)?;
            return if self.vm.borrow_mut().global_set(name.as_bytes(), v) {
                Ok(())
            } else {
                Err(herr(format!("couldn't write global {name}: the program has no such global")))
            };
        }
        let o = match self.to_value(obj)? {
            Value::Obj(o) => o,
            _ => return Err(HostError::NotARef(obj)),
        };
        let v = self.to_value(value)?;
        let (id, text) = self.key_name(name);
        rustydream_bvm::Host::set_var(&mut **self.world.borrow_mut(), o, rustydream_bvm::Name { id, text: &text }, v).map_err(herr)
    }
    fn call(&self, obj: HostValue, name: &str, args: &[HostValue]) -> Res<HostValue> {
        let recv = self.to_value(obj)?;
        let argv = args.iter().map(|a| self.to_value(*a)).collect::<Res<Vec<_>>>()?;
        let Value::Obj(o) = recv else { return Err(HostError::NotARef(obj)) };
        let mut w = self.world.borrow_mut();
        let mut vm = self.vm.borrow_mut();
        let ty = rustydream_bvm::Host::type_of(&**w, o).ok_or_else(|| herr(format!("{name}: the object has no type")))?;
        let proc = vm
            .find_str(name.as_bytes())
            .and_then(|id| vm.find_proc(ty, id))
            .ok_or_else(|| herr(format!("the object has no proc `{name}`")))?;
        let out = vm.call_sync(&mut **w, proc, Value::Obj(o), argv).map_err(|e| herr(format!("proc `{name}` failed: {}", e.message)))?;
        drop((w, vm));
        self.to_host(&out)
    }
    fn call_global(&self, name: &str, args: &[HostValue]) -> Res<HostValue> {
        if name == "byondapi_stack_trace" {
            let msg = args.first().and_then(|a| self.to_value(*a).ok()).map(|v| text_of(&v)).unwrap_or_default();
            self.world.borrow_mut().gap(format!("verdigris stack trace: {msg}"));
            return Ok(HostValue::null());
        }
        let argv = args.iter().map(|a| self.to_value(*a)).collect::<Res<Vec<_>>>()?;
        let mut w = self.world.borrow_mut();
        let mut vm = self.vm.borrow_mut();
        let proc = vm.find_global_proc(name.as_bytes()).ok_or_else(|| herr(format!("no global proc `{name}`")))?;
        let out = vm.call_sync(&mut **w, proc, Value::Null, argv).map_err(|e| herr(format!("global proc `{name}` failed: {}", e.message)))?;
        drop((w, vm));
        self.to_host(&out)
    }
    fn release(&self, _value: HostValue) {}
    fn runtime_error(&self, message: &str) {
        self.world.borrow_mut().gap(format!("verdigris runtime error: {message}"));
    }
}
