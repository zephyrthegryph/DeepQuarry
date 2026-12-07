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
            if crate::stackdump::ext_on() {
                let t = std::time::Instant::now();
                let r = rustydream_natives_rustg::call(func, &texts);
                crate::stackdump::note_ext(&format!("rust_g:{func}"), 0, t.elapsed().as_nanos() as u64);
                return match r {
                    Ok(s) => Ok(Value::text(&s)),
                    Err(e) => Err(format!("{e}")),
                };
            }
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
            // `BWORLD_EXT_TRACE=<a|b>`: every call of a bind whose name contains one of the parts, with its arguments (lists shown
            // by their items, nested one level) and its caller.
            if let Some(pat) = std::env::var("BWORLD_EXT_TRACE").ok().filter(|p| p.split('|').any(|p| !p.is_empty() && name.contains(p))) {
                let _ = pat;
                let shown: Vec<String> = args.iter().take(12).map(|a| self.trace_value(a, 1)).collect();
                let caller = vm.host_caller.map_or_else(|| "-".to_string(), |p| vm.proc_label(p));
                eprintln!("[ext-trace] t{} {name} by {caller}: [{}]", self.time, shown.join(", "));
            }
            // Boot profile (`stackdump.rs`): the crossing (argument and result conversion) apart from the work inside the bind
            // (its own host reads and writes and any DM it runs included).
            let prof = crate::stackdump::ext_on();
            let t0 = std::time::Instant::now();
            let host = VgHost { world: RefCell::new(self), vm: RefCell::new(vm) };
            let mut values = Vec::with_capacity(args.len());
            for a in args {
                values.push(host.to_host(a).map_err(|e| format!("verdigris {name}: {e}"))?);
            }
            let t1 = std::time::Instant::now();
            let out = vg_host::with_host(&host, || call(&mut values)).map_err(|e| format!("verdigris {name}: {e:?}"));
            let t2 = std::time::Instant::now();
            let res = out.and_then(|out| host.to_value(out).map_err(|e| format!("verdigris {name}: result: {e}")));
            drop(host);
            if prof {
                let conv = (t1 - t0).as_nanos() as u64 + t2.elapsed().as_nanos() as u64;
                crate::stackdump::note_ext(&format!("verdigris:{name}"), conv, (t2 - t1).as_nanos() as u64);
            }
            if self.heat_trace.is_some() {
                self.heat_trace_after(vm, &name, args);
            }
            return res;
        }
        self.gap(format!("ext library {lib} has no native"));
        Err(format!("no native library `{lib}` (function `{func}`)"))
    }
}

impl World {
    /// `BWORLD_HEAT_TRACE`: reads the traced turf's solid temperature through the `heat_turf_temperature` bind after the bind
    /// `name` ran, and prints a line when it changed or when the bind was handed the turf itself (a registration or a set).
    fn heat_trace_after(&mut self, vm: &mut Vm, name: &str, args: &[Value]) {
        let Some([x, y, z]) = self.heat_trace else { return };
        let Some(turf) = self.turf_at(x, y, z) else { return };
        let Some(bind) = vg_host::binds().find(|b| b.symbol == "heat_turf_temperature_ffi") else { return };
        let call = bind.call;
        let now = {
            let host = VgHost { world: RefCell::new(self), vm: RefCell::new(vm) };
            let Ok(t) = host.to_host(&Value::Obj(turf)) else { return };
            let mut values = vec![t];
            match vg_host::with_host(&host, || call(&mut values)) {
                Ok(v) if v.is_num() => v.get_number().ok(),
                _ => None,
            }
        };
        let named = args.iter().any(|a| matches!(a, Value::Obj(o) if *o == turf));
        // Once, when the traced cell first moves from its seed: what the heat core reads for it and its neighbours, through the
        // same host calls a bind makes (an `Err` is a var the turf does not have; `boot_turf` skips a turf without `_air`).
        if self.heat_trace_last.is_some() && now != self.heat_trace_last && !self.heat_trace_reported {
            self.heat_trace_reported = true;
            self.heat_trace_report(vm, x, y, z);
        }
        if now != self.heat_trace_last || named {
            let caller = vm.host_caller.map_or_else(|| "-".to_string(), |p| vm.proc_label(p));
            let shown: Vec<String> = args.iter().take(8).map(|a| match a {
                Value::Obj(o) if *o == turf => "<traced turf>".to_string(),
                Value::Num(n) => format!("{n}"),
                Value::Str(s) => format!("{:?}", String::from_utf8_lossy(&s[..s.len().min(40)])),
                other => other.kind_name().to_string(),
            }).collect();
            eprintln!(
                "[heat-trace] t{} {name} by {caller}: {:?} -> {:?} args [{}]",
                self.time,
                self.heat_trace_last,
                now,
                shown.join(", ")
            );
            self.heat_trace_last = now;
        }
    }
}

impl World {
    /// A short text of a value for the ext trace: numbers, texts, object types, list items to `depth`.
    fn trace_value(&self, v: &Value, depth: u32) -> String {
        match v {
            Value::Num(n) => format!("{n}"),
            Value::Str(s) => format!("{:?}", String::from_utf8_lossy(&s[..s.len().min(40)])),
            Value::Obj(o) => self.obj(*o).ty.map_or_else(|| "object".to_string(), |t| String::from_utf8_lossy(self.image.string(self.image.types[t.index()].path)).into_owned()),
            Value::List(l) if depth > 0 => {
                let items = self.lists.get(*l).map(|x| x.items.clone()).unwrap_or_default();
                let shown: Vec<String> = items.iter().take(16).map(|i| self.trace_value(i, depth - 1)).collect();
                format!("list({}{})", shown.join(", "), if items.len() > 16 { format!(", ... {} items", items.len()) } else { String::new() })
            }
            other => other.kind_name().to_string(),
        }
    }

    /// The `BWORLD_HEAT_TRACE` neighbourhood report: for the traced turf, its four neighbours and the turfs above and below,
    /// the type, the vars `boot_turf` reads (as a bind reads them), and the heat core's temperature and properties.
    fn heat_trace_report(&mut self, vm: &mut Vm, x: i32, y: i32, z: i32) {
        let binds: Vec<_> = ["heat_turf_temperature_ffi", "heat_turf_properties_ffi"]
            .iter()
            .filter_map(|n| vg_host::binds().find(|b| b.symbol == *n).map(|b| (*n, b.call)))
            .collect();
        // Then a row westward and eastward (`BWORLD_HEAT_TRACE_ROW=<n>` cells each way, default 0): where the gradient leads.
        let row: i32 = std::env::var("BWORLD_HEAT_TRACE_ROW").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        let mut cells: Vec<(i32, i32, i32, String)> = [(0, 0, 0, "traced"), (0, 1, 0, "north"), (0, -1, 0, "south"), (1, 0, 0, "east"), (-1, 0, 0, "west"), (0, 0, 1, "above"), (0, 0, -1, "below")]
            .iter()
            .map(|(a, b, c, d)| (*a, *b, *c, (*d).to_string()))
            .collect();
        for k in 2..=row {
            cells.push((-k, 0, 0, format!("west{k}")));
            cells.push((k, 0, 0, format!("east{k}")));
        }
        for (dx, dy, dz, label) in cells {
            let label = label.as_str();
            let Some(t) = self.turf_at(x + dx, y + dy, z + dz) else { continue };
            let ty = self.obj(t).ty.map(|ty| String::from_utf8_lossy(self.image.string(self.image.types[ty.index()].path)).into_owned()).unwrap_or_default();
            let area = self.obj(t).loc.and_then(|a| self.obj(a).ty).map(|ty| String::from_utf8_lossy(self.image.string(self.image.types[ty.index()].path)).into_owned()).unwrap_or_default();
            let host = VgHost { world: RefCell::new(self), vm: RefCell::new(vm) };
            let Ok(h) = host.to_host(&Value::Obj(t)) else { continue };
            let mut vars = Vec::new();
            for v in ["initial_gas_mix", "init_air", "_air", "blocks_air", "air_z_open", "immutable_atmos", "heat_space_cell", "heat_capacity", "thermal_conductivity", "initial_temperature", "temperature", "density", "opacity"] {
                let shown = match vg_host::Host::var_read(&host, h, v) {
                    Ok(r) if r.is_num() => format!("{}", r.get_number().unwrap_or(f32::NAN)),
                    Ok(r) if r.is_str() => format!("{:?}", r.get_string().unwrap_or_default()),
                    Ok(r) if r.is_null() => "null".to_string(),
                    Ok(r) => format!("<type {}>", r.get_type()),
                    Err(_) => "Err".to_string(),
                };
                vars.push(format!("{v}={shown}"));
            }
            let mut core = Vec::new();
            for (n, call) in &binds {
                let mut values = vec![h];
                let r = vg_host::with_host(&host, || call(&mut values));
                core.push(match r {
                    Ok(v) if v.is_num() => format!("{n}={}", v.get_number().unwrap_or(f32::NAN)),
                    Ok(v) if v.is_null() => format!("{n}=null"),
                    Ok(v) => match vg_host::Host::list_values(&host, v) {
                        Ok(items) => format!("{n}={:?}", items.iter().map(|i| i.get_number().unwrap_or(f32::NAN)).collect::<Vec<_>>()),
                        Err(_) => format!("{n}=<value>"),
                    },
                    Err(e) => format!("{n}=Err({e})"),
                });
            }
            // The turf's air as the gas core holds it (reading it binds the turf's air datum, as any `return_air()` does).
            if label == "traced" {
                let air = vg_host::Host::call(&host, h, "return_air", &[]);
                if let Ok(mix) = air {
                    for n in ["total_moles_hook_ffi", "return_temperature_hook_ffi", "heat_cap_hook_ffi", "return_volume_hook_ffi"] {
                        if let Some(b) = vg_host::binds().find(|b| b.symbol == n) {
                            let mut values = vec![mix];
                            let r = vg_host::with_host(&host, || (b.call)(&mut values));
                            core.push(match r {
                                Ok(v) if v.is_num() => format!("air.{n}={}", v.get_number().unwrap_or(f32::NAN)),
                                Ok(_) => format!("air.{n}=<value>"),
                                Err(e) => format!("air.{n}=Err({e})"),
                            });
                        }
                    }
                } else if let Err(e) = air {
                    core.push(format!("return_air=Err({e})"));
                }
                // Heat-network edges on the turf's solid (kind 1) and air (kind 2), and the network's books.
                for (n, mut values) in [("heat_reservoir_links_ffi", vec![HostValue::new_num(1.0), h]), ("heat_reservoir_links_ffi", vec![HostValue::new_num(2.0), h]), ("heat_books_ffi", vec![])] {
                    if let Some(b) = vg_host::binds().find(|b| b.symbol == n) {
                        let r = vg_host::with_host(&host, || (b.call)(&mut values));
                        core.push(match r {
                            Ok(v) => match vg_host::Host::list_values(&host, v) {
                                Ok(items) => format!("{n}={:?}", items.iter().take(24).map(|i| i.get_number().unwrap_or(f32::NAN)).collect::<Vec<_>>()),
                                Err(_) => format!("{n}=<value>"),
                            },
                            Err(e) => format!("{n}=Err({e})"),
                        });
                    }
                }
            }
            eprintln!("[heat-trace] cell {label} ({},{},{}) {ty} in {area}: {} | {}", x + dx, y + dy, z + dz, vars.join(" "), core.join(" "));
        }
    }
}

/// The `.dmb` value tags of type paths (`ValueKind`): a type crosses the bind boundary as `(tag, type index)`.
const TYPE_TAGS: [u8; 8] = [8, 9, 10, 11, 32, 36, 63, 89];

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
            // A type path goes as BYOND passes it: its path tag (8 mob, 9 movable, 10 atom, 11 area, 32 datum, ...) and the type's index. Verdigris keys
            // caches by it (`air_template()` keys by the turf's `type`): passed as an error, every turf type read as 0 and an airless floor took the
            // first turf's template (space: an immutable 2.7 K reservoir under every airless floor, which drained their solid heat).
            Value::Type { tag, ty } => HostValue::from_raw(*tag, ty.0),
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
        } else if TYPE_TAGS.contains(&kind) {
            Value::Type { tag: kind, ty: rustydream_image::TypeId(h.raw_bits()) }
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
        let mut l = w.lists.get_mut(rustydream_bvm::ListId(list.raw_bits())).ok_or(HostError::NotAList(list))?;
        let mut fresh = rustydream_bvm::DmList::from_items(vals);
        fresh.alist = l.alist;
        fresh.vars_of = l.vars_of;
        l.set_all(fresh);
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
            let ok = self.vm.borrow_mut().global_set(&mut **self.world.borrow_mut(), name.as_bytes(), v);
            return if ok {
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
