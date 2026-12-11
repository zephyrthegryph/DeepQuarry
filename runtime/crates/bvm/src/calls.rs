//! Calls: static, dynamic, `..()`, `.()`, `call()`, `new`, named arguments.

use rustydream_image::{Insn, Operand, ProcId, ProcOwner, StrId, TypeId, VarRef};

use crate::host::Host;
use crate::value::Value;
use crate::ids::ObjId;
use crate::vm::{word, Fiber, RetMode, Step, Trap, Vm, VmError};

/// Evaluated call arguments.
#[derive(Clone, Debug, Default)]
pub(crate) struct CallArgs {
    pub pos: Vec<Value>,
    pub named: Vec<(Vec<u8>, Value)>,
}

impl CallArgs {
    fn positional(pos: Vec<Value>) -> CallArgs {
        CallArgs { pos, named: Vec::new() }
    }
}

/// What `new` of a type runs ([`Vm::new_plan`]): its `New` (own or inherited), its initializers leaf to root, and whether it
/// is an `/image` built by the built-in `image()` (no `New` of its own under `/image`).
#[derive(Debug)]
pub(crate) struct NewPlan {
    pub new_proc: Option<ProcId>,
    pub inits: Box<[ProcId]>,
    pub image_builtin: bool,
    /// Set when a subtype gives a constant to a variable an ancestor's initializer builds (`premium = null` under
    /// `premium = list(...)`): the initializers, root first, each with the constants to put back after it ([`Vm::init_shadows`]).
    pub sync_inits: Option<Box<[(ProcId, Box<[(StrId, rustydream_image::Const)]>)]>>,
}

/// The proc a `Call` operand names, before the receiver decides which override runs.
#[derive(Clone, Copy, Debug)]
pub(crate) enum CallTarget {
    Dynamic(StrId),
    Static(ProcId),
}

impl Vm {
    /// Evaluate the variable chain of a `Call`: sets the Cache register to the receiver.
    fn call_target<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, var: &VarRef) -> Result<CallTarget, Trap> {
        match var {
            VarRef::StaticProc(p) | VarRef::StaticVerb(p) => Ok(CallTarget::Static(*p)),
            VarRef::DynamicProc(s) | VarRef::DynamicVerb(s) => Ok(CallTarget::Dynamic(*s)),
            VarRef::SetCache(a, b) => {
                let v = self.read_var(host, fib, a)?;
                self.set_cache(host, fib, v);
                self.call_target(host, fib, b)
            }
            _ => Err(Trap::Runtime("a call operand does not name a proc".into())),
        }
    }

    /// Pop the arguments of a call whose count operand is `n` (0xffff: one arglist).
    fn pop_call_args<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, n: usize) -> Result<CallArgs, Trap> {
        if n == 0xffff {
            let v = Vm::pop(fib)?;
            return self.expand_arglist(host, v);
        }
        Ok(CallArgs::positional(Vm::popn(fib, n)?))
    }

    /// Turn the list of an `arglist` call into arguments: string keys are named,
    /// anything else is positional.
    pub(crate) fn expand_arglist<H: Host>(&mut self, host: &mut H, v: Value) -> Result<CallArgs, Trap> {
        let id = match v {
            Value::List(l) => l,
            Value::Null => return Ok(CallArgs::default()),
            other => return Err(Trap::Runtime(format!("arglist() of {}", other.kind_name()))),
        };
        let list = host.lists().get(id).ok_or_else(|| Trap::Runtime("bad arglist".into()))?;
        let mut out = CallArgs::default();
        for (i, k) in list.items.iter().enumerate() {
            match (&list.assoc, k) {
                (Some(a), Value::Str(s)) => out.named.push((s.to_vec(), a[i].clone())),
                (Some(a), Value::Num(_)) => out.pos.push(a[i].clone()),
                _ => out.pos.push(k.clone()),
            }
        }
        Ok(out)
    }

    /// Place named arguments by parameter name; gaps take the parameter default.
    fn bind_args(&mut self, proc: ProcId, a: CallArgs) -> Result<Vec<Value>, Trap> {
        let mut args = a.pos;
        if a.named.is_empty() {
            return Ok(args);
        }
        // Parameter names are compared in the image (no copy of the parameter list per call).
        let image = self.image.clone();
        let params = &image.procs[proc.index()].params;
        let mut filled: Vec<bool> = vec![true; args.len()];
        for (name, v) in a.named {
            if let Some(i) = params.iter().position(|p| image.string(p.name) == name.as_slice()) {
                if args.len() <= i {
                    args.resize(i + 1, Value::Null);
                    filled.resize(i + 1, false);
                }
                args[i] = v;
                filled[i] = true;
            } else {
                if std::env::var_os("BVM_ERR_TRACE").is_some() {
                    let d = &self.image.procs[proc.index()];
                    let path = d.path.map(|p| String::from_utf8_lossy(self.image.string(p)).into_owned());
                    let params: Vec<String> = params.iter().map(|p| String::from_utf8_lossy(image.string(p.name)).into_owned()).collect();
                    eprintln!("[bvm-err] bad arg name '{}' binding {path:?} owner {:?} params {params:?}", String::from_utf8_lossy(&name), d.owner);
                }
                return Err(Trap::Runtime(format!("bad arg name '{}'", String::from_utf8_lossy(&name))));
            }
        }
        for i in 0..args.len() {
            if !filled[i] {
                args[i] = self.const_value(&params[i].default);
            }
        }
        Ok(args)
    }

    /// Push a frame for `proc`.
    pub(crate) fn enter<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, proc: ProcId, src: Value, args: CallArgs, mode: RetMode) -> Result<(), Trap> {
        if fib.frames.len() >= self.max_depth {
            // DreamDaemon 516.1687's text, both lines (corpus `sp2_recursion_limit_spawned`, host `sp2h_recursion_limit`).
            return Err(Trap::Runtime("Maximum recursion level reached (perhaps there is an infinite loop)\nTo avoid this safety check, set world.loop_checks=0.".into()));
        }
        // The replacement table (`replace.rs`): one bounds test while nothing is installed.
        if let Some(i) = self.repl.slot(proc) {
            if matches!(mode, RetMode::Push) {
                return self.enter_replaced(host, fib, i, proc, src, args);
            }
        }
        let usr = fib.frames.last().map(|f| f.usr.clone()).unwrap_or(Value::Null);
        let args = self.bind_args(proc, args)?;
        self.push_frame(host, fib, proc, src, usr, args, mode);
        Ok(())
    }

    /// [`Vm::enter`] for a positional call whose `n` arguments are the top of the value stack: they move into the frame without
    /// a vector (aot-10). A replaced proc takes the general path.
    pub(crate) fn enter_stack<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, proc: ProcId, src: Value, n: usize) -> Result<(), Trap> {
        let base = fib.frames.last().map(|f| f.base).unwrap_or(0);
        if fib.stack.len() < base + n {
            return Err(Trap::Runtime("value stack underflow".into()));
        }
        if fib.frames.len() >= self.max_depth || self.repl.slot(proc).is_some() {
            let args = self.pop_args_pooled(fib, n)?;
            return self.enter(host, fib, proc, src, CallArgs { pos: args, named: Vec::new() }, RetMode::Push);
        }
        let usr = fib.frames.last().map(|f| f.usr.clone()).unwrap_or(Value::Null);
        self.push_frame_stack(host, fib, proc, src, usr, n, RetMode::Push);
        Ok(())
    }

    fn finish_call(fib: &mut Fiber, result: Value) {
        fib.stack.push(result);
    }

    /// Run the proc `target` on the receiver in the Cache register.
    fn dispatch_call<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, target: CallTarget, args: CallArgs) -> Result<(), Trap> {
        let recv = Vm::frame(fib).cache.clone();
        let (name, stat) = match target {
            CallTarget::Dynamic(s) => (s, None),
            CallTarget::Static(p) => {
                let def = &self.image.procs[p.index()];
                if !matches!(def.owner, ProcOwner::Type(_)) {
                    // A world proc redefined later in the program (`/world/RunUnattendedFunctions()` over `/world/proc/...`): the call
                    // site names the first definition, the most derived one runs and reaches it through `..()`.
                    let head = def.name.and_then(|n| self.world_procs.get(&n).copied());
                    let is_world_proc = head.is_some() && self.is_world_chain(p);
                    let src = if is_world_proc { Value::Obj(host.world()) } else { Value::Null };
                    let target = if is_world_proc { head.unwrap_or(p) } else { p };
                    return self.enter(host, fib, target, src, args, RetMode::Push);
                }
                (def.name.ok_or_else(|| Trap::Runtime("call of an unnamed proc".into()))?, Some(p))
            }
        };
        match &recv {
            Value::Obj(o) => {
                let found = match host.type_of(*o) {
                    Some(ty) if stat.is_some_and(|p| self.image.procs[p.index()].is_verb) => stat.map(|p| self.verb_override(ty, p)),
                    // A name no proc has runs the verb of that name (`call(obj, "name")()`, the game's
                    // `after(src, delay, VERB_REF(fit_viewport))` on a /client verb; host corpus `call_by_name_verb`).
                    Some(ty) => self.find_proc(ty, name).or_else(|| self.find_verb_by_name(ty, name)),
                    None if *o == host.world() => self.world_procs.get(&name).copied(),
                    None => None,
                };
                match found.or(stat) {
                    Some(p) => self.enter(host, fib, p, recv.clone(), args, RetMode::Push),
                    None => self.call_unknown(host, fib, &recv, name, args),
                }
            }
            Value::Null => Err(Trap::Runtime(format!(
                "Cannot execute null.{}().",
                String::from_utf8_lossy(self.image.string(name))
            ))),
            _ => match stat {
                Some(p) if matches!(recv, Value::Type { .. }) => self.enter(host, fib, p, recv.clone(), args, RetMode::Push),
                _ => self.call_unknown(host, fib, &recv, name, args),
            },
        }
    }

    /// A proc the image does not define on `recv`: a list built-in, then the host.
    fn call_unknown<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, recv: &Value, name: StrId, args: CallArgs) -> Result<(), Trap> {
        let text = self.image.string(name).to_vec();
        let mut all = args.pos;
        for (_, v) in args.named {
            all.push(v);
        }
        if let Value::List(l) = recv {
            if let Some(r) = host.list_proc_first(*l, &text, &all) {
                Self::finish_call(fib, r.map_err(Trap::Runtime)?);
                return Ok(());
            }
            if let Some(v) = self.list_proc(host, *l, &text, &all)? {
                if matches!(text.as_slice(), b"Add" | b"Remove" | b"Cut" | b"Insert" | b"Swap" | b"Splice" | b"RemoveAll") {
                    host.list_changed(*l).map_err(Trap::Runtime)?;
                }
                Self::finish_call(fib, v);
                return Ok(());
            }
        }
        if let Some(o) = self.regex_id(recv) {
            if let Some(v) = self.regex_method(host, o, &text, &all)? {
                Self::finish_call(fib, v);
                return Ok(());
            }
        }
        match host.call_proc(recv, &text, &all).map_err(Trap::Runtime)? {
            Some(v) => {
                Self::finish_call(fib, v);
                Ok(())
            }
            None => Err(Trap::Runtime(format!(
                "undefined proc: {}.{}()",
                recv.kind_name(),
                String::from_utf8_lossy(&text)
            ))),
        }
    }

    /// `..()`: the next definition above the running proc.
    fn call_parent<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, args: CallArgs) -> Result<(), Trap> {
        let (proc, src) = {
            let f = Vm::frame(fib);
            (f.proc, f.src.clone())
        };
        match self.parent_proc(proc) {
            Some(p) => self.enter(host, fib, p, src, args, RetMode::Push),
            None => {
                let name = self.image.procs[proc.index()].name.map(|n| self.image.string(n).to_vec()).unwrap_or_default();
                // `..()` of a `Del()` reached the built-in: the object is deleted (`lifetime.rs`).
                if name == b"Del" {
                    if let Value::Obj(o) = src {
                        self.builtin_delete(host, o).map_err(Trap::Runtime)?;
                        Self::finish_call(fib, Value::Null);
                        return Ok(());
                    }
                }
                let mut all = args.pos;
                for (_, v) in args.named {
                    all.push(v);
                }
                let v = match host.call_parent_vm(self, &src, &name, &all) {
                    Some(r) => r,
                    None => host.call_parent(&src, &name, &all),
                }
                .map_err(Trap::Runtime)?;
                Self::finish_call(fib, v);
                Ok(())
            }
        }
    }

    /// `call(path)(args)`: a global proc named by a value.
    fn call_path<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, path: &Value, args: CallArgs) -> Result<(), Trap> {
        match path {
            Value::Proc(p) => {
                let def = &self.image.procs[p.index()];
                if matches!(def.owner, ProcOwner::Type(_)) {
                    let src = Vm::frame(fib).src.clone();
                    self.enter(host, fib, *p, src, args, RetMode::Push)
                } else {
                    self.enter(host, fib, *p, Value::Null, args, RetMode::Push)
                }
            }
            Value::Str(s) => {
                let name = s.strip_prefix(b"/proc/").unwrap_or(s);
                match self.find_global_proc(name) {
                    Some(p) => self.enter(host, fib, p, Value::Null, args, RetMode::Push),
                    None => {
                        let _ = host;
                        Err(Trap::Runtime("bad proc".into()))
                    }
                }
            }
            _ => Err(Trap::Runtime("bad proc".into())),
        }
    }

    /// The image's interned name of a proc spelled as in source: the image keeps display names
    /// (`build_ship_names` is `build ship names`, `_x` is ` x`), so a runtime text is mapped the same way.
    pub(crate) fn proc_name_id(&mut self, text: &[u8]) -> Option<StrId> {
        if let Some(hit) = self.proc_name_cache.get(text) {
            return *hit;
        }
        let id = self.proc_name_id_uncached(text);
        // Bounded: texts built at run time could otherwise grow it without end.
        if self.proc_name_cache.len() >= 1 << 16 {
            self.proc_name_cache.clear();
        }
        self.proc_name_cache.insert(text.into(), id);
        id
    }

    fn proc_name_id_uncached(&self, text: &[u8]) -> Option<StrId> {
        if text.contains(&b'_') {
            let spaced: Vec<u8> = text.iter().map(|&c| if c == b'_' { b' ' } else { c }).collect();
            if let Some(id) = self.find_str(&spaced) {
                return Some(id);
            }
        }
        self.find_str(text)
    }

    /// `call(obj, name)(args)`.
    fn call_by_name<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, obj: Value, name: &Value, args: CallArgs) -> Result<(), Trap> {
        if let Value::Proc(p) = name {
            return self.enter(host, fib, *p, obj, args, RetMode::Push);
        }
        let Value::Str(n) = name else {
            return Err(Trap::Runtime("bad proc".into()));
        };
        if matches!(obj, Value::Str(_)) {
            // `call(lib, fn)(...)` with a library name that is not a constant (checked on 516.1687).
            return Err(Trap::Runtime("library call must use a constant library name or call_ext()".into()));
        }
        // `call(obj, "/T/proc/name")`: a proc path names the proc by its last segment.
        let mut short: &[u8] = n;
        for marker in [&b"/proc/"[..], &b"/verb/"[..]] {
            if let Some(at) = n.windows(marker.len()).rposition(|w| w == marker) {
                short = &n[at + marker.len()..];
            }
        }
        let Some(id) = self.proc_name_id(short) else {
            // No string in the image spells the name (a proc with `set name = "Psychic Whisper"` is listed under that name, and
            // nothing else says `psychic whisper`): the proc is found by the last segment of its path (host corpus
            // `call_by_name_set_name_only`).
            if let Value::Obj(o) = &obj {
                if let Some(ty) = host.type_of(*o) {
                    let want: Vec<u8> = short.to_vec();
                    let mut found = None;
                    'by_path: for t in self.type_chain(ty) {
                        for p in &self.image.types[t.index()].procs {
                            let def = &self.image.procs[p.index()];
                            let Some(path) = def.path else { continue };
                            let path = self.image.string(path);
                            if path.rsplit(|&c| c == b'/').next() == Some(want.as_slice()) {
                                found = Some(*p);
                                break 'by_path;
                            }
                        }
                    }
                    if let Some(p) = found {
                        return self.enter(host, fib, p, obj, args, RetMode::Push);
                    }
                }
            }
            return Err(Trap::Runtime(format!("undefined proc: {}", String::from_utf8_lossy(n))));
        };
        self.set_cache(host, fib, obj);
        self.dispatch_call(host, fib, CallTarget::Dynamic(id), args)
    }

    /// The most derived verb named `name` (either spelling, `find_proc`'s) on `ty`'s chain; a verb with `set name = "Fit
    /// Viewport"` is found by the last segment of its path, as `find_proc` finds such a proc.
    fn find_verb_by_name(&mut self, ty: TypeId, name: StrId) -> Option<ProcId> {
        let alt = self.alt_spelling(name);
        let want: Vec<u8> = self.image.string(name).iter().map(|&c| if c == b' ' { b'_' } else { c }).collect();
        let mut by_path = None;
        for t in self.type_chain(ty) {
            let info = &self.image.types[t.index()];
            for p in info.verbs.iter().chain(info.procs.iter()) {
                let def = &self.image.procs[p.index()];
                if !def.is_verb {
                    continue;
                }
                if def.name == Some(name) || (alt.is_some() && def.name == alt) {
                    return Some(*p);
                }
                if by_path.is_none() {
                    if let Some(path) = def.path {
                        let path = self.image.string(path);
                        if path.rsplit(|&c| c == b'/').next() == Some(want.as_slice()) {
                            by_path = Some(*p);
                        }
                    }
                }
            }
        }
        by_path
    }

    /// Constant variable defaults of `tid`'s chain onto `obj`, root first so a subtype overrides.
    fn apply_defaults<H: Host>(&mut self, host: &mut H, obj: ObjId, tid: TypeId) -> Result<(), Trap> {
        let chain = self.type_chain(tid);
        // Constant defaults, root first so a subtype overrides.
        for t in chain.iter().rev() {
            let mut sets = Vec::new();
            {
                let def = &self.image.types[t.index()];
                for d in &def.var_decls {
                    sets.push((d.name, d.default));
                }
                for (n, c) in &def.var_defaults {
                    sets.push((*n, *c));
                }
            }
            for (n, c) in sets {
                if matches!(c, rustydream_image::Const::Hidden(_)) {
                    continue;
                }
                let v = self.const_value(&c);
                let text = self.image.string(n).to_vec();
                host.set_var(obj, crate::host::Name { id: n, text: &text }, v).map_err(Trap::Runtime)?;
            }
        }
        Ok(())
    }

    /// For each initializer of `tid`'s chain, root first: the variables it builds that a type below it (down to `tid`) gives a
    /// constant instead, with the constant of the type nearest `tid`.
    pub(crate) fn init_shadows(&self, tid: TypeId) -> Vec<(ProcId, Box<[(StrId, rustydream_image::Const)]>)> {
        use rustydream_image::Const;
        let chain = self.type_chain(tid); // leaf first
        let own = |t: TypeId| -> Vec<(StrId, Const)> {
            let def = &self.image.types[t.index()];
            def.var_decls.iter().filter(|d| d.flags & 1 == 0).map(|d| (d.name, d.default)).chain(def.var_defaults.iter().copied()).collect()
        };
        let mut out = Vec::new();
        for (i, t) in chain.iter().enumerate().rev() {
            let Some(init) = self.image.types[t.index()].initializer else { continue };
            let built: Vec<StrId> = own(*t).into_iter().filter(|(_, c)| matches!(c, Const::Hidden(_))).map(|(n, _)| n).collect();
            let mut back = Vec::new();
            for n in built {
                // The nearest declaration below this type (leaf first) decides; a Hidden one is that type's own initializer's.
                let nearest = chain[..i].iter().find_map(|b| own(*b).into_iter().find(|(m, _)| *m == n).map(|(_, c)| c));
                if let Some(c) = nearest.filter(|c| !matches!(c, Const::Hidden(_))) {
                    back.push((n, c));
                }
            }
            out.push((init, back.into_boxed_slice()));
        }
        out
    }

    /// Run `steps` (from [`Vm::init_shadows`]) on `obj` to completion, putting each one's shadowed constants back after it.
    fn run_inits_shadowed<H: Host>(&mut self, host: &mut H, obj: ObjId, steps: &[(ProcId, Box<[(StrId, rustydream_image::Const)]>)]) -> Result<(), Trap> {
        for (init, back) in steps {
            self.call_sync(host, *init, Value::Obj(obj), Vec::new()).map_err(|e| Trap::Runtime(e.message))?;
            for (n, c) in back.iter() {
                let v = self.const_value(c);
                let text = self.image.string(*n).to_vec();
                host.set_var(obj, crate::host::Name { id: *n, text: &text }, v).map_err(Trap::Runtime)?;
            }
        }
        Ok(())
    }

    /// `tid`'s initializers on `obj`, root first, each to completion (the shadowed constants put back: [`Vm::init_shadows`]).
    fn run_inits_now<H: Host>(&mut self, host: &mut H, obj: ObjId, tid: TypeId) -> Result<(), Trap> {
        let plan = self.new_plan(tid);
        if let Some(steps) = &plan.sync_inits {
            return self.run_inits_shadowed(host, obj, steps);
        }
        for init in plan.inits.iter().rev() {
            self.call_sync(host, *init, Value::Obj(obj), Vec::new()).map_err(|e| Trap::Runtime(e.message))?;
        }
        Ok(())
    }

    /// The instance initializers of `obj`'s type, root first, each to completion: for an object the host makes without `new`
    /// (a connecting `/client`: its `var/list/x = list()` declarations hold their lists before `client/New()`).
    pub fn init_object<H: Host>(&mut self, host: &mut H, obj: ObjId) -> Result<(), VmError> {
        let Some(tid) = host.type_of(obj) else { return Ok(()) };
        self.run_inits_now(host, obj, tid).map_err(|t| VmError {
            message: match t {
                Trap::Runtime(m) => m,
                _ => "initializer trapped".into(),
            },
            proc: None,
            pc: 0,
            unimplemented: None,
        })
    }

    /// Construct the objects the host made itself (see [`Host::take_host_created`]): the initializer procs root to leaf, then
    /// `New()` with no arguments, each to completion (a sleep detaches as in [`Vm::call_sync`]).
    pub(crate) fn construct_host_created<H: Host>(&mut self, host: &mut H) -> Result<(), Trap> {
        let made = host.take_host_created();
        for obj in made {
            let Some(tid) = host.type_of(obj) else { continue };
            self.run_inits_now(host, obj, tid)?;
            if let Some(p) = self.new_name.and_then(|n| self.find_proc(tid, n)) {
                self.call_sync(host, p, Value::Obj(obj), Vec::new()).map_err(|e| Trap::Runtime(e.message))?;
            }
        }
        Ok(())
    }

    /// `new tid(args)` run to completion: a host built-in that has to make a DM object (`matrix(...)` is `/matrix/New`).
    pub fn new_sync<H: Host>(&mut self, host: &mut H, tid: TypeId, args: Vec<Value>) -> Result<Value, VmError> {
        let fail = |m: String| VmError { message: m, proc: None, pc: 0, unimplemented: None };
        let obj = host.new_object(tid).map_err(fail)?;
        if !host.new_object_has_defaults() {
            self.apply_defaults(host, obj, tid).map_err(|t| match t {
                Trap::Runtime(m) => fail(m),
                _ => fail("new: defaults trapped".into()),
            })?;
        }
        host.place_created(obj, args.first().unwrap_or(&Value::Null));
        self.run_inits_now(host, obj, tid).map_err(|t| match t {
            Trap::Runtime(m) => fail(m),
            _ => fail("new: initializer trapped".into()),
        })?;
        if let Some(p) = self.new_name.and_then(|n| self.find_proc(tid, n)) {
            self.call_sync(host, p, Value::Obj(obj), args)?;
        }
        Ok(Value::Obj(obj))
    }

    /// `new type(args)`.
    pub(crate) fn new_value<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, ty: Value, mut args: CallArgs) -> Result<(), Trap> {
        // `new "/icon"(...)`: a type named by text.
        let ty = match &ty {
            Value::Str(path) => match self.type_by_path(path) {
                Some(t) => Value::Type { tag: 32, ty: t },
                None => return Err(Trap::Runtime(format!("Cannot create objects of type {}.", String::from_utf8_lossy(path)))),
            },
            _ => ty,
        };
        // `new /type{var = value}`: an instance prototype, its type plus a proc that sets the overrides; it runs after the type's
        // initializers and before New() (host corpus `census_new_instance`).
        let mut inst_init = None;
        let ty = match ty {
            Value::Inst(i) => match self.image.instances.get(i as usize) {
                Some(rec) => {
                    inst_init = rec.init;
                    Value::Type { tag: rec.kind, ty: rec.ty }
                }
                None => return Err(Trap::Runtime(format!("Cannot create objects of type instance {i}."))),
            },
            other => other,
        };
        let tid = match &ty {
            Value::Type { ty, .. } => *ty,
            // `new /list(a, b, ...)`: a list of a items, each a new list of b items, and so on; the last size's items are null
            // (a trailing 0 makes them empty lists: rogueminer's `new/list(w, w, 0)`; host corpus `new_list_zero_dimension`).
            Value::Prim(40) => {
                let sizes: Vec<usize> = args.pos.iter().map(|v| v.as_num().unwrap_or(0.0).max(0.0) as usize).collect();
                fn build<H: Host>(host: &mut H, sizes: &[usize]) -> Value {
                    let n = sizes.first().copied().unwrap_or(0);
                    let items: Vec<Value> = if sizes.len() > 1 { (0..n).map(|_| build(host, &sizes[1..])).collect() } else { vec![Value::Null; n] };
                    Value::List(host.lists().alloc_items(items))
                }
                let v = build(host, &sizes);
                fib.stack.push(v);
                return Ok(());
            }
            Value::Prim(p) => {
                let all: Vec<Value> = args.pos.iter().cloned().chain(args.named.iter().map(|(_, v)| v.clone())).collect();
                match host.new_prim(*p, &all).map_err(Trap::Runtime)? {
                    Some(v) => {
                        fib.stack.push(v);
                        return Ok(());
                    }
                    None => return Err(Trap::Runtime(format!("Cannot create objects of type {}.", String::from_utf8_lossy(&self.to_text(host, &ty))))),
                }
            }
            other => return Err(Trap::Runtime(format!("Cannot create objects of type {}.", if other.is_null() { "null".to_string() } else { other.kind_name().to_string() }))),
        };
        if Some(tid) == self.regex_ty {
            let all: Vec<Value> = args.pos.iter().cloned().chain(args.named.iter().map(|(_, v)| v.clone())).collect();
            let v = self.regex_new(host, &all)?;
            fib.stack.push(v);
            return Ok(());
        }
        let replaced = host.replace_turf(tid, args.pos.first().unwrap_or(&Value::Null));
        let obj = match replaced {
            Some(t) => {
                // The same reference, now of another type: its `vars` list names the old type's variables.
                self.vars_lists.remove(&t);
                t
            }
            None => host.new_object(tid).map_err(Trap::Runtime)?,
        };
        // A replaced turf is reset by the host and takes its new type's defaults here; a fresh object may have them already.
        if replaced.is_some() || !host.new_object_has_defaults() {
            self.apply_defaults(host, obj, tid)?;
        }
        if replaced.is_none() {
            host.place_created(obj, args.pos.first().unwrap_or(&Value::Null));
        }
        // Frames to run, deepest first: New, then the initializers leaf to root
        // (so the root's initializer runs first). The type's part of the plan is worked out once per type ([`NewPlan`]).
        let plan = self.new_plan(tid);
        let new_proc = plan.new_proc;
        // `new /image(icon, loc, icon_state = ...)`: with no `New` of its own the type is built by the built-in
        // `image()` (named arguments included), which the host knows; the inherited `/datum/New` takes none of them.
        if plan.image_builtin {
            host.new_builtin_args(obj, &args.pos, &args.named).map_err(Trap::Runtime)?;
            args = CallArgs::default();
        }
        // The built-in `New` does something only with arguments (an atom's `loc`, an image's icon, an exception's text).
        if new_proc.is_none() && !(args.pos.is_empty() && args.named.is_empty()) {
            let all: Vec<Value> = args.pos.iter().cloned().chain(args.named.iter().map(|(_, v)| v.clone())).collect();
            host.call_parent(&Value::Obj(obj), b"New", &all).map_err(Trap::Runtime)?;
        }
        // A constant a subtype gives to a variable an ancestor's initializer builds wins over it, as on DreamDaemon (host corpus
        // `list_default_overridden_null`): those initializers run here to completion, each followed by the constants.
        let frame_inits: &[ProcId] = match &plan.sync_inits {
            Some(steps) => {
                self.run_inits_shadowed(host, obj, steps)?;
                &[]
            }
            None => &plan.inits,
        };
        let steps = new_proc.map(|p| (p, true)).into_iter().chain(inst_init.map(|p| (p, false))).chain(frame_inits.iter().map(|&p| (p, false)));
        let mut args = Some(args);
        let mut any = false;
        for (i, (p, is_new)) in steps.enumerate() {
            any = true;
            let mode = if i == 0 { RetMode::PushValue(Value::Obj(obj)) } else { RetMode::Discard };
            let a = if is_new { args.take().unwrap_or_default() } else { CallArgs::default() };
            self.enter(host, fib, p, Value::Obj(obj), a, mode)?;
        }
        if !any {
            fib.stack.push(Value::Obj(obj));
        }
        Ok(())
    }

    /// The type's part of a `new` ([`NewPlan`]), worked out at its first `new`.
    fn new_plan(&mut self, tid: TypeId) -> std::sync::Arc<NewPlan> {
        if let Some(Some(p)) = self.new_plans.get(tid.index()) {
            return p.clone();
        }
        let chain = self.type_chain(tid);
        let new_proc = self.new_name.and_then(|n| self.find_proc(tid, n));
        let image_builtin = match self.image_ty {
            Some(img) => {
                let own_new = new_proc.is_some_and(|p| match self.image.procs[p.index()].owner {
                    ProcOwner::Type(o) => self.is_subtype(o, img),
                    _ => false,
                });
                self.is_subtype(tid, img) && !own_new
            }
            None => false,
        };
        let inits: Box<[ProcId]> = chain.iter().filter_map(|t| self.image.types[t.index()].initializer).collect();
        let shadowed = self.init_shadows(tid);
        let sync_inits = shadowed.iter().any(|(_, s)| !s.is_empty()).then(|| shadowed.into_boxed_slice());
        let plan = std::sync::Arc::new(NewPlan { new_proc, inits, image_builtin, sync_inits });
        if self.new_plans.len() <= tid.index() {
            self.new_plans.resize(tid.index() + 1, None);
        }
        self.new_plans[tid.index()] = Some(plan.clone());
        plan
    }

    pub(crate) fn exec_call<H: Host>(&mut self, host: &mut H, fib: &mut Fiber, insn: &Insn) -> Result<Step, Trap> {
        let op = insn.opcode;
        match op {
            0x29 | 0x2a => {
                let n = word(insn, 1) as usize;
                let args = self.pop_call_args(host, fib, n)?;
                let Some(Operand::Var(var)) = insn.operands.first() else {
                    return Err(Trap::Runtime("bad Call operand".into()));
                };
                let target = self.call_target(host, fib, var)?;
                self.dispatch_call(host, fib, target, args)?;
            }
            0x2b | 0xcb => {
                let args = if op == 0x2b {
                    let n = word(insn, 0) as usize;
                    let mut all = Vm::popn(fib, n + 1)?;
                    let path = all.remove(0);
                    (path, CallArgs::positional(all))
                } else {
                    let list = Vm::pop(fib)?;
                    let path = Vm::pop(fib)?;
                    (path, self.expand_arglist(host, list)?)
                };
                self.call_path(host, fib, &args.0, args.1)?;
            }
            0x2c | 0x2d | 0xc9 => {
                let args = match op {
                    0x2c => CallArgs::positional(fib.args_of(fib.frames.len() - 1).to_vec()),
                    0x2d => {
                        let n = word(insn, 0) as usize;
                        CallArgs::positional(Vm::popn(fib, n)?)
                    }
                    _ => {
                        let l = Vm::pop(fib)?;
                        self.expand_arglist(host, l)?
                    }
                };
                self.call_parent(host, fib, args)?;
            }
            0x2e | 0x2f | 0xca => {
                let args = match op {
                    0x2e => CallArgs::positional(fib.args_of(fib.frames.len() - 1).to_vec()),
                    0x2f => {
                        let n = word(insn, 0) as usize;
                        CallArgs::positional(Vm::popn(fib, n)?)
                    }
                    _ => {
                        let l = Vm::pop(fib)?;
                        self.expand_arglist(host, l)?
                    }
                };
                let (proc, src) = {
                    let f = Vm::frame(fib);
                    (f.proc, f.src.clone())
                };
                self.enter(host, fib, proc, src, args, RetMode::Push)?;
            }
            0x30 => {
                let n = word(insn, 0) as usize;
                let args = self.pop_call_args(host, fib, n)?;
                let proc = ProcId(word(insn, 1));
                self.enter(host, fib, proc, Value::Null, args, RetMode::Push)?;
            }
            0xcd => {
                let l = Vm::pop(fib)?;
                let args = self.expand_arglist(host, l)?;
                let proc = ProcId(word(insn, 0));
                self.enter(host, fib, proc, Value::Null, args, RetMode::Push)?;
            }
            0xb5 | 0xcc => {
                let (obj, name, args) = if op == 0xb5 {
                    let n = word(insn, 0) as usize;
                    let mut all = Vm::popn(fib, n + 2)?;
                    let rest = all.split_off(2);
                    let name = all.pop().unwrap_or(Value::Null);
                    let obj = all.pop().unwrap_or(Value::Null);
                    (obj, name, CallArgs::positional(rest))
                } else {
                    let l = Vm::pop(fib)?;
                    let name = Vm::pop(fib)?;
                    let obj = Vm::pop(fib)?;
                    (obj, name, self.expand_arglist(host, l)?)
                };
                self.call_by_name(host, fib, obj, &name, args)?;
            }
            0x01 | 0xcf => {
                let (ty, args) = if op == 0x01 {
                    // The arguments are above the type: no vector for an argument-less `new`, no shift for the rest.
                    let n = word(insn, 0) as usize;
                    let args = if n == 0 { CallArgs::default() } else { CallArgs::positional(Vm::popn(fib, n)?) };
                    (Vm::pop(fib)?, args)
                } else {
                    let l = Vm::pop(fib)?;
                    let ty = Vm::pop(fib)?;
                    (ty, self.expand_arglist(host, l)?)
                };
                self.new_value(host, fib, ty, args)?;
            }
            _ => return Err(Trap::Unimplemented(op)),
        }
        Ok(Step::Next)
    }
}
