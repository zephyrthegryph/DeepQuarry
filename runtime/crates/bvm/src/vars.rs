//! Variable accessors: locals, arguments, globals, fields and the receiver
//! Cache register.
//!
//! A variable operand is a chain. `SetCache(a, b)` evaluates `a`, makes its
//! value the Cache register, then evaluates `b` against it; a bare `Field(x)`
//! reads or writes `x` of whatever the Cache register holds (initially `src`).
//! The register persists across instructions.

use rustydream_image::{StrId, VarRef};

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
    Field(ObjId, StrId),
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

    fn read_field<H: Host>(&mut self, host: &mut H, recv: &Value, name: StrId) -> Result<Value, Trap> {
        let text = self.name_of(name);
        match recv {
            Value::Obj(o) if text == b"parent_type" => match host.type_of(*o).and_then(|t| self.image.types[t.index()].parent) {
                Some(p) => Ok(Value::Type { tag: 0x20, ty: p }),
                None => Ok(Value::Null),
            },
            Value::Obj(o) => host.get_var(*o, Name { id: name, text: &text }).map_err(Trap::Runtime),
            Value::List(l) => match text.as_slice() {
                b"len" => {
                    let n = host.lists().get(*l).map(|x| x.len()).unwrap_or(0);
                    Ok(Value::Num(n as f32))
                }
                b"type" => Ok(Value::Prim(40)),
                _ => Err(Trap::Runtime(format!("list has no var {}", String::from_utf8_lossy(&text)))),
            },
            Value::Type { tag, ty } if text == b"parent_type" => match self.image.types[ty.index()].parent {
                Some(p) => Ok(Value::Type { tag: *tag, ty: p }),
                None => Ok(Value::Null),
            },
            Value::Null => Err(Trap::Runtime(format!(
                "Cannot read null.{}",
                String::from_utf8_lossy(&text)
            ))),
            other => {
                let r = self.src_text(host, other);
                Err(Trap::Runtime(format!("Cannot read {}.{}", r, String::from_utf8_lossy(&text))))
            }
        }
    }

    pub(crate) fn args_list<H: Host>(&mut self, host: &mut H, fib: &mut Fiber) -> Value {
        let f = Vm::frame(fib);
        if let Some(l) = f.args_list {
            return Value::List(l);
        }
        let items = f.args[..f.passed.min(f.args.len())].to_vec();
        let id = host.lists().alloc_items(items);
        Vm::frame(fib).args_list = Some(id);
        Value::List(id)
    }

    pub(crate) fn read_var<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, var: &VarRef) -> Result<Value, Trap> {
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
                let recv = Vm::frame(fib).cache.clone();
                self.read_field(host, &recv, *name)
            }
            VarRef::SetCache(a, b) => {
                let v = self.read_var(host, fib, a)?;
                Vm::frame(fib).cache = v;
                self.read_var(host, fib, b)
            }
            VarRef::Initial(inner) => self.read_initial(host, fib, inner),
            VarRef::Caller | VarRef::Callee => Err(Trap::Unimplemented(0x33)),
            VarRef::IsSaved(_) | VarRef::DynamicProc(_) | VarRef::DynamicVerb(_) | VarRef::StaticProc(_) | VarRef::StaticVerb(_) => {
                Err(Trap::Runtime("this variable operand cannot be read as a value".into()))
            }
        }
    }

    /// `initial(x)`: the declared default of a variable.
    fn read_initial<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, inner: &VarRef) -> Result<Value, Trap> {
        match inner {
            VarRef::SetCache(a, b) => {
                let v = self.read_var(host, fib, a)?;
                Vm::frame(fib).cache = v;
                self.read_initial(host, fib, b)
            }
            VarRef::Field(name) => {
                let recv = Vm::frame(fib).cache.clone();
                match recv {
                    Value::Obj(o) => {
                        if let Some(ty) = host.type_of(o) {
                            for t in self.type_chain(ty) {
                                let def = &self.image.types[t.index()];
                                let hit = def.var_defaults.iter().find(|(n, _)| n == name).map(|(_, c)| *c);
                                if let Some(c) = hit {
                                    return Ok(self.const_value(&c));
                                }
                                let decl = def.var_decls.iter().find(|d| d.name == *name).map(|d| d.default);
                                if let Some(c) = decl {
                                    return Ok(self.const_value(&c));
                                }
                            }
                        }
                        let text = self.name_of(*name);
                        host.initial_var(o, Name { id: *name, text: &text }).map_err(Trap::Runtime)
                    }
                    Value::Type { ty, .. } => {
                        for t in self.type_chain(ty) {
                            let def = &self.image.types[t.index()];
                            let hit = def.var_defaults.iter().find(|(n, _)| n == name).map(|(_, c)| *c);
                            if let Some(c) = hit {
                                return Ok(self.const_value(&c));
                            }
                        }
                        Ok(Value::Null)
                    }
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
                    Value::Obj(o) => Place::Field(o, *name),
                    Value::List(l) if self.image.string(*name) == b"len" => Place::ListLen(l),
                    Value::Null => {
                        return Err(Trap::Runtime(format!(
                            "Cannot modify null.{}.",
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
                Vm::frame(fib).cache = v;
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
            Place::Field(o, n) => {
                let text = self.name_of(*n);
                host.get_var(*o, Name { id: *n, text: &text }).map_err(Trap::Runtime)
            }
            Place::ListLen(l) => Ok(Value::Num(host.lists().get(*l).map(|x| x.len()).unwrap_or(0) as f32)),
            Place::Elem(l, k) => self.list_index(host, *l, k).map_err(Trap::Runtime),
            Place::CacheReg => Ok(Vm::frame(fib).cache.clone()),
            Place::KeyReg => Ok(Vm::frame(fib).cache_key.clone()),
            Place::Discard => Ok(Value::Null),
        }
    }

    pub(crate) fn write_place<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, place: &Place, v: Value) -> Result<(), Trap> {
        match place {
            Place::Local(i) => {
                let f = Vm::frame(fib);
                if *i >= f.locals.len() {
                    f.locals.resize(*i + 1, Value::Null);
                }
                f.locals[*i] = v;
            }
            Place::Arg(i) => {
                let f = Vm::frame(fib);
                if *i >= f.args.len() {
                    f.args.resize(*i + 1, Value::Null);
                }
                f.args[*i] = v;
            }
            Place::Global(i) => {
                if *i >= self.globals.len() {
                    self.globals.resize(*i + 1, Value::Null);
                }
                self.globals[*i] = v;
            }
            Place::Dot => Vm::frame(fib).dot = v,
            Place::Src => Vm::frame(fib).src = v,
            Place::Usr => Vm::frame(fib).usr = v,
            Place::Field(o, n) => {
                let text = self.name_of(*n);
                host.set_var(*o, Name { id: *n, text: &text }, v).map_err(Trap::Runtime)?;
            }
            Place::ListLen(l) => {
                let n = v.as_num().unwrap_or(0.0).max(0.0) as usize;
                let list = host.lists().get_mut(*l).ok_or_else(|| Trap::Runtime("bad list".into()))?;
                if n <= list.len() {
                    list.truncate(n);
                } else {
                    while list.len() < n {
                        list.push(Value::Null);
                    }
                }
            }
            Place::Elem(l, k) => self.list_set_index(host, *l, k, v).map_err(Trap::Runtime)?,
            Place::CacheReg => Vm::frame(fib).cache = v,
            Place::KeyReg => Vm::frame(fib).cache_key = v,
            Place::Discard => {}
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
            Value::List(l) => self.list_index(host, *l, key).map_err(Trap::Runtime),
            Value::Obj(_) => match self.user_proc(host, list, b"operator[]", vec![key.clone()])? {
                Some(v) => Ok(v),
                None => Err(Trap::Runtime(format!("Cannot index {}", list.kind_name()))),
            },
            Value::Null => Err(Trap::Runtime("cannot read from list".into())),
            Value::GlobalVars => match key {
                Value::Str(name) => Ok(self
                    .find_str(name)
                    .and_then(|id| self.global_names.get(&id).copied())
                    .map_or(Value::Null, |i| self.globals[i].clone())),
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
            Value::List(l) => self.list_set_index(host, *l, key, v).map_err(Trap::Runtime),
            Value::Null => Err(Trap::Runtime("Cannot modify null[...]".into())),
            Value::GlobalVars => match key {
                Value::Str(name) => match self.find_str(name).and_then(|id| self.global_names.get(&id).copied()) {
                    Some(i) => {
                        self.globals[i] = v;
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

    /// `L[key]` read. The `vars` list of an object reads the object's variable.
    pub(crate) fn list_index<H: Host>(&mut self, host: &mut H, l: ListId, key: &Value) -> Result<Value, String> {
        if let (Some(o), Value::Str(name)) = (host.lists().get(l).and_then(|x| x.vars_of), key) {
            return match self.find_str(name) {
                Some(id) => host.get_var(o, Name { id, text: name }),
                None => Ok(Value::Null),
            };
        }
        host.lists().index(l, key)
    }

    /// `L[key] = v`. The `vars` list of an object writes the object's variable.
    pub(crate) fn list_set_index<H: Host>(&mut self, host: &mut H, l: ListId, key: &Value, v: Value) -> Result<(), String> {
        if let (Some(o), Value::Str(name)) = (host.lists().get(l).and_then(|x| x.vars_of), key) {
            return match self.find_str(name) {
                Some(id) => host.set_var(o, Name { id, text: name }, v),
                None => Err(format!("undefined var: {}", String::from_utf8_lossy(name))),
            };
        }
        host.lists().set_index(l, key, v)
    }
}
