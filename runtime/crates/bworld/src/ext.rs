//! `load_ext` / `call_ext` / `call_lib`: rust-g in process and the verdigris binds over this world.
//!
//! A handle is `load_ext(library, function)`; the value is its index plus one. rust-g is called with text
//! arguments (`rustydream-natives-rustg`). Verdigris binds run over [`VgHost`], an implementation of
//! `vg_host::Host` for the world store. Re-entering DM from a bind (`call`, `call_global`) needs the interpreter, which
//! a `Host` method does not have: `Host::builtin_vm` hands the interpreter to these functions, and the bind host reads
//! globals and runs DM procs through it. The error report (`byondapi_stack_trace`) is recorded under a gap name and answers null as BYOND does.
//!
//! `BVM_PROFILE=1` (or `BWORLD_EXT_PROFILE=1` alone, which leaves the interpreter unprofiled) counts every native call by
//! function ([`ExtStat`]): calls, wall time, the part spent finding the function (dispatch), converting arguments and the
//! result, in `Host` callbacks (and how many), and in DM code a callback ran. `[ext-profile]` tables are printed when the
//! world logs `Initializations complete`, with every `BWORLD_LIVE_EVERY` line (counted since that point) and at the end of a boot.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::time::Instant;

use rustydream_bvm::fxhash::FxHashMap;
use rustydream_bvm::{ObjId, Text, Value, Vm};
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

/// The world's native-call state: handles, the strings handed to verdigris, the traces and the counters.
pub struct ExtState {
    /// `load_ext` handles, resolved: the handle value is the index plus one.
    pub(crate) handles: Vec<ExtTarget>,
    /// `call(lib, func)` targets by the two texts (resolved on the first call with those texts).
    pub(crate) by_text: FxHashMap<(Text, Text), ExtTarget>,
    /// `BWORLD_EXT_TRACE=<a|b>`, read once: the name parts whose verdigris binds are traced.
    pub(crate) trace: Option<Vec<String>>,
    /// `BWORLD_HEAT_TRACE=x,y,z`: after every verdigris call, the solid temperature of that turf is read and every change
    /// is printed (`[heat-trace]`: world time, the bind, its DM caller, old -> new); the last value read.
    pub(crate) heat_trace: Option<[i32; 3]>,
    pub(crate) heat_trace_last: Option<f32>,
    /// The neighbourhood report of the traced turf was printed (once per run).
    pub(crate) heat_trace_reported: bool,
    /// Strings handed to verdigris binds, by id (they outlive one call).
    pub(crate) strings: Vec<Text>,
    pub(crate) string_ids: FxHashMap<Text, u32>,
    /// The id of a string by the address of the very `Text` stored under it (a value that is that text crosses with no
    /// hashing of its bytes; the table keeps the allocation alive, so an address found here is never reused).
    pub(crate) string_ptrs: FxHashMap<usize, u32>,
    /// `BVM_PROFILE` / `BWORLD_EXT_PROFILE`: the per-function counters.
    pub prof: Option<Box<ExtProfile>>,
}

/// What a `load_ext` handle or a `call(lib, func)` names, found once: calling it does no string work and no search.
#[derive(Clone)]
pub(crate) enum ExtTarget {
    /// A rust-g function; `note` is the gap note each call counts (`note: rust-g call <func>`).
    RustG { sym: rustydream_natives_rustg::Symbol, note: std::sync::Arc<str> },
    /// A verdigris bind; `traced` is whether `BWORLD_EXT_TRACE` names it.
    Verdigris { bind: &'static vg_host::NativeBind, traced: bool },
    /// The verdigris library without such a bind (each call fails with its name).
    NoBind { name: std::sync::Arc<str> },
    /// A library with no native here, or a rust-g name rust-g does not have (each call fails with both names).
    Unknown { lib: std::sync::Arc<str>, func: std::sync::Arc<str> },
}

impl ExtTarget {
    /// The name the counters and traces use.
    fn name(&self) -> &str {
        match self {
            ExtTarget::RustG { sym, .. } => sym.name(),
            ExtTarget::Verdigris { bind, .. } => bind.symbol,
            ExtTarget::NoBind { name } => name,
            ExtTarget::Unknown { func, .. } => func.strip_prefix("byond:").unwrap_or(func),
        }
    }
}

/// The verdigris bind with export name `symbol` (`<fn>_ffi`).
fn find_bind(symbol: &str) -> Option<&'static vg_host::NativeBind> {
    vg_host::binds().find(|b| b.symbol == symbol)
}

impl ExtState {
    /// What `(lib, func)` names: the library is chosen as before (a name containing `rust_g`, then `verdigris`).
    fn resolve(&self, lib: &str, func: &str) -> ExtTarget {
        if lib.contains("rust_g") {
            return match rustydream_natives_rustg::resolve(func) {
                Some(sym) => ExtTarget::RustG { sym, note: format!("note: rust-g call {func}").into() },
                None => ExtTarget::Unknown { lib: lib.into(), func: func.into() },
            };
        }
        if lib.contains("verdigris") {
            // Referencing the table links the binds into the process.
            let _ = rustydream_natives_verdigris::registered_binds().len();
            let name = func.strip_prefix("byond:").unwrap_or(func);
            return match find_bind(name) {
                Some(bind) => {
                    let traced = self.trace.as_ref().is_some_and(|parts| parts.iter().any(|p| name.contains(p.as_str())));
                    ExtTarget::Verdigris { bind, traced }
                }
                None => ExtTarget::NoBind { name: name.into() },
            };
        }
        ExtTarget::Unknown { lib: lib.into(), func: func.into() }
    }
}

impl ExtState {
    pub fn from_env() -> Self {
        let profiled = std::env::var_os("BVM_PROFILE").is_some() || std::env::var_os("BWORLD_EXT_PROFILE").is_some();
        Self {
            handles: Vec::new(),
            by_text: FxHashMap::default(),
            trace: std::env::var("BWORLD_EXT_TRACE").ok().map(|p| p.split('|').filter(|p| !p.is_empty()).map(str::to_string).collect()),
            heat_trace: std::env::var("BWORLD_HEAT_TRACE").ok().and_then(|s| {
                let v: Vec<i32> = s.split(',').filter_map(|p| p.trim().parse().ok()).collect();
                (v.len() == 3).then(|| [v[0], v[1], v[2]])
            }),
            heat_trace_last: None,
            heat_trace_reported: false,
            strings: Vec::new(),
            string_ids: FxHashMap::default(),
            string_ptrs: FxHashMap::default(),
            prof: profiled.then(|| Box::new(ExtProfile::new())),
        }
    }
}

/// What native calls of one function cost (`BVM_PROFILE`). Times are wall nanoseconds and nest: a bind that runs DM code
/// which calls another native counts that call in its `dm_ns`, and the inner call is counted under its own name too.
#[derive(Clone, Copy, Debug, Default)]
pub struct ExtStat {
    pub calls: u64,
    /// From the interpreter's call to the return value, everything included.
    pub total_ns: u64,
    /// Finding the function: the handle, the library and function names, the bind search, trace flags, gap notes.
    pub dispatch_ns: u64,
    /// Arguments to the native's form and its result back.
    pub conv_ns: u64,
    /// `Host` callbacks other than DM calls (string, list and var operations), their time and count.
    pub cb_calls: u64,
    pub cb_ns: u64,
    /// `Host::call` / `Host::call_global`: DM code a bind ran, their time and count.
    pub dm_calls: u64,
    pub dm_ns: u64,
}

impl ExtStat {
    fn add(&mut self, o: &ExtStat) {
        self.calls += o.calls;
        self.total_ns += o.total_ns;
        self.dispatch_ns += o.dispatch_ns;
        self.conv_ns += o.conv_ns;
        self.cb_calls += o.cb_calls;
        self.cb_ns += o.cb_ns;
        self.dm_calls += o.dm_calls;
        self.dm_ns += o.dm_ns;
    }
    fn minus(&self, o: &ExtStat) -> ExtStat {
        ExtStat {
            calls: self.calls - o.calls,
            total_ns: self.total_ns - o.total_ns,
            dispatch_ns: self.dispatch_ns - o.dispatch_ns,
            conv_ns: self.conv_ns - o.conv_ns,
            cb_calls: self.cb_calls - o.cb_calls,
            cb_ns: self.cb_ns - o.cb_ns,
            dm_calls: self.dm_calls - o.dm_calls,
            dm_ns: self.dm_ns - o.dm_ns,
        }
    }
    /// The function's own work: what is left after dispatch, conversion, callbacks and DM code.
    pub fn own_ns(&self) -> u64 {
        self.total_ns.saturating_sub(self.dispatch_ns + self.conv_ns + self.cb_ns + self.dm_ns)
    }
}

/// The counters by function, the totals of outermost calls only (a nested call is inside its caller's time), and the
/// snapshot taken at `Initializations complete` (later tables count from it).
pub struct ExtProfile {
    pub by_name: HashMap<String, ExtStat>,
    pub top: ExtStat,
    depth: u32,
    started: Instant,
    boot: Option<(HashMap<String, ExtStat>, ExtStat, Instant)>,
}

impl ExtProfile {
    fn new() -> Self {
        Self { by_name: HashMap::new(), top: ExtStat::default(), depth: 0, started: crate::run::epoch(), boot: None }
    }

    fn record(&mut self, name: &str, s: &ExtStat, outermost: bool) {
        match self.by_name.get_mut(name) {
            Some(e) => e.add(s),
            None => {
                self.by_name.insert(name.to_string(), *s);
            }
        }
        if outermost {
            self.top.add(s);
        }
    }

    /// Print the table of the 30 functions with the most time, and the totals. `label` `boot` also takes the snapshot later
    /// tables count from; any other label prints what happened since it (or since the start when there is none).
    pub fn report(&mut self, label: &str) {
        let now = Instant::now();
        let (rows, top, since): (Vec<(String, ExtStat)>, ExtStat, Instant) = match (&self.boot, label) {
            (Some((by, top, at)), l) if l != "boot" => (
                self.by_name.iter().map(|(k, v)| (k.clone(), by.get(k).map_or(*v, |b| v.minus(b)))).filter(|r| r.1.calls > 0).collect(),
                self.top.minus(top),
                *at,
            ),
            _ => (self.by_name.iter().map(|(k, v)| (k.clone(), *v)).collect(), self.top, self.started),
        };
        let mut rows = rows;
        rows.sort_by(|a, b| b.1.total_ns.cmp(&a.1.total_ns).then(a.0.cmp(&b.0)));
        let wall = now.duration_since(since).as_nanos().max(1) as f64;
        let ms = |n: u64| n as f64 / 1e6;
        let native = top.total_ns.saturating_sub(top.dm_ns);
        eprintln!(
            "[ext-profile] {label}: {:.1} s wall, {} outermost native calls, {:.1} ms in natives excluding DM they ran ({:.2} % of wall): dispatch {:.1} ms ({:.3} %), conversion {:.1} ms ({:.3} %), callbacks {:.1} ms in {} ({:.3} %), own work {:.1} ms ({:.3} %); DM run by binds {:.1} ms in {} calls",
            wall / 1e9,
            top.calls,
            ms(native),
            native as f64 * 100.0 / wall,
            ms(top.dispatch_ns),
            top.dispatch_ns as f64 * 100.0 / wall,
            ms(top.conv_ns),
            top.conv_ns as f64 * 100.0 / wall,
            ms(top.cb_ns),
            top.cb_calls,
            top.cb_ns as f64 * 100.0 / wall,
            ms(top.own_ns()),
            top.own_ns() as f64 * 100.0 / wall,
            ms(top.dm_ns),
            top.dm_calls,
        );
        eprintln!("[ext-profile] {label}: by function, most time first (ms; ns per call):");
        eprintln!("[ext-profile]   {:>9} {:>9} {:>8} {:>8} {:>8} {:>10} {:>8} {:>8} {:>8} {:>7}  function", "calls", "total", "dispatch", "conv", "cb", "cb calls", "dm", "own", "ns/call", "cb/call");
        for (name, s) in rows.iter().take(30) {
            eprintln!(
                "[ext-profile]   {:>9} {:>9.2} {:>8.2} {:>8.2} {:>8.2} {:>10} {:>8.2} {:>8.2} {:>8.0} {:>7.1}  {name}",
                s.calls,
                ms(s.total_ns),
                ms(s.dispatch_ns),
                ms(s.conv_ns),
                ms(s.cb_ns),
                s.cb_calls,
                ms(s.dm_ns),
                ms(s.own_ns()),
                s.total_ns as f64 / s.calls.max(1) as f64,
                s.cb_calls as f64 / s.calls.max(1) as f64,
            );
        }
        if label == "boot" && self.boot.is_none() {
            self.boot = Some((self.by_name.clone(), self.top, now));
        }
    }
}

fn ns_since(t: Instant) -> u64 {
    t.elapsed().as_nanos() as u64
}

impl World {
    /// The `[ext-profile]` tables (`BVM_PROFILE` / `BWORLD_EXT_PROFILE`; nothing when the counters are off).
    pub fn ext_report(&mut self, label: &str) {
        if let Some(p) = self.ext.prof.as_mut() {
            p.report(label);
        }
    }

    /// `load_ext(lib, func)`: resolved here, once.
    pub fn ext_load(&mut self, lib: &Value, func: &Value) -> Value {
        let target = self.ext.resolve(&text_of(lib), &text_of(func));
        self.ext.handles.push(target);
        Value::Num(self.ext.handles.len() as f32)
    }

    /// `call_ext(handle)(args)`.
    pub fn ext_call(&mut self, vm: &mut Vm, handle: &Value, args: &[Value]) -> Result<Value, String> {
        let t0 = self.ext.prof.is_some().then(Instant::now);
        let h = match handle {
            Value::Num(n) if *n >= 1.0 => *n as usize,
            _ => return Err("call_ext on a value that is not a load_ext handle".into()),
        };
        let target = self.ext.handles.get(h - 1).cloned().ok_or("call_ext on an unknown handle")?;
        self.ext_dispatch_counted(vm, &target, args, t0)
    }

    /// `call(lib, func)(args)`: two texts are resolved once per pair (`ExtState::by_text`); anything else every call.
    pub fn lib_call(&mut self, vm: &mut Vm, lib: &Value, func: &Value, args: &[Value]) -> Result<Value, String> {
        let t0 = self.ext.prof.is_some().then(Instant::now);
        let target = match (lib, func) {
            (Value::Str(l), Value::Str(f)) => match self.ext.by_text.get(&(l.clone(), f.clone())) {
                Some(t) => t.clone(),
                None => {
                    let t = self.ext.resolve(&text_of(lib), &text_of(func));
                    self.ext.by_text.insert((l.clone(), f.clone()), t.clone());
                    t
                }
            },
            _ => self.ext.resolve(&text_of(lib), &text_of(func)),
        };
        self.ext_dispatch_counted(vm, &target, args, t0)
    }

    /// `ext_dispatch` under the counters when they are on (`t0` is when the interpreter's call reached the host).
    fn ext_dispatch_counted(&mut self, vm: &mut Vm, target: &ExtTarget, args: &[Value], t0: Option<Instant>) -> Result<Value, String> {
        let Some(t0) = t0 else { return self.ext_dispatch(vm, target, args, None) };
        let outermost = self.ext.prof.as_mut().map_or(true, |p| {
            p.depth += 1;
            p.depth == 1
        });
        let mut st = ExtStat { calls: 1, ..ExtStat::default() };
        let out = self.ext_dispatch(vm, target, args, Some((t0, &mut st)));
        st.total_ns = ns_since(t0);
        if let Some(p) = self.ext.prof.as_mut() {
            p.depth -= 1;
            p.record(target.name(), &st, outermost);
        }
        out
    }

    /// A gap note counted once more; the text is formatted once, on the first call.
    fn gap_note(&mut self, note: &str) {
        match self.gaps.get_mut(note) {
            Some(n) => *n += 1,
            None => self.gap(note),
        }
    }

    fn ext_dispatch(&mut self, vm: &mut Vm, target: &ExtTarget, args: &[Value], prof: Option<(Instant, &mut ExtStat)>) -> Result<Value, String> {
        // Counted: each `lap` charges the time since the previous one to a part of the call.
        let mut lap = Lap::new(prof);
        match target {
            ExtTarget::RustG { sym, note } => {
                self.gap_note(note);
                lap.to(|s| &mut s.dispatch_ns);
                // Each argument goes straight to the bytes rust-g's C string is made of (one copy; invalid UTF-8 is replaced as before).
                let texts = args.iter().map(|a| match a {
                    Value::Str(s) => String::from_utf8_lossy(s).into_owned().into_bytes(),
                    other => text_of(other).into_bytes(),
                });
                // The C strings are built inside the call: their time is counted as the call's own.
                let sd = crate::stackdump::ext_on().then(Instant::now);
                let out = rustydream_natives_rustg::call_symbol(*sym, texts);
                if let Some(t) = sd {
                    crate::stackdump::note_ext(&format!("rust_g:{}", sym.name()), 0, ns_since(t));
                }
                lap.skip();
                let res = match out {
                    Ok(s) => Ok(Value::text(&s)),
                    Err(e) => Err(format!("{e}")),
                };
                lap.to(|s| &mut s.conv_ns);
                res
            }
            ExtTarget::Verdigris { bind, traced } => {
                let name = bind.symbol;
                let call = bind.call;
                // `BWORLD_EXT_TRACE=<a|b>`: every call of a bind whose name contains one of the parts, with its arguments (lists shown
                // by their items, nested one level) and its caller.
                if *traced {
                    let shown: Vec<String> = args.iter().take(12).map(|a| self.trace_value(a, 1)).collect();
                    let caller = vm.host_caller.map_or_else(|| "-".to_string(), |p| vm.proc_label(p));
                    eprintln!("[ext-trace] t{} {name} by {caller}: [{}]", self.time, shown.join(", "));
                }
                lap.to(|s| &mut s.dispatch_ns);
                // Boot profile (`stackdump.rs`): the crossing (argument and result conversion) apart from the work inside the bind
                // (its own host reads and writes and any DM it runs included).
                let sd = crate::stackdump::ext_on().then(Instant::now);
                let host = VgHost::new(self, vm, lap.on());
                let mut values = ArgBuf::new(args.len());
                for (slot, a) in values.as_mut().iter_mut().zip(args) {
                    *slot = host.to_host(a).map_err(|e| format!("verdigris {name}: {e}"))?;
                }
                lap.to(|s| &mut s.conv_ns);
                let t1 = sd.map(|_| Instant::now());
                let out = vg_host::with_host(&host, || call(values.as_mut())).map_err(|e| format!("verdigris {name}: {e:?}"));
                let t2 = sd.map(|_| Instant::now());
                lap.skip();
                let res = out.and_then(|out| host.to_value(out).map_err(|e| format!("verdigris {name}: result: {e}")));
                lap.to(|s| &mut s.conv_ns);
                if let (Some(t0), Some(t1), Some(t2)) = (sd, t1, t2) {
                    let conv = (t1 - t0).as_nanos() as u64 + t2.elapsed().as_nanos() as u64;
                    crate::stackdump::note_ext(&format!("verdigris:{name}"), conv, (t2 - t1).as_nanos() as u64);
                }
                if let Some(st) = lap.stat() {
                    let (cb, dm) = (host.cb.get(), host.dm.get());
                    st.cb_calls += cb.0;
                    st.cb_ns += cb.1;
                    st.dm_calls += dm.0;
                    st.dm_ns += dm.1;
                }
                drop(host);
                if self.ext.heat_trace.is_some() {
                    self.heat_trace_after(vm, name, args);
                }
                res
            }
            ExtTarget::NoBind { name } => {
                self.gap(format!("verdigris: no bind {name}"));
                Err(format!("verdigris has no bind `{name}`"))
            }
            ExtTarget::Unknown { lib, func } => {
                if lib.contains("rust_g") {
                    // What rust-g answers for a name it lacks, as the call used to (the note is counted first).
                    self.gap(format!("note: rust-g call {func}"));
                    return Err(format!("{}", rustydream_natives_rustg::CallError::UnknownSymbol(func.to_string())));
                }
                self.gap(format!("ext library {lib} has no native"));
                Err(format!("no native library `{lib}` (function `{func}`)"))
            }
        }
    }
}

/// A bind's arguments: up to 8 inline, more on the heap. No allocation for the common arity.
enum ArgBuf {
    Inline([HostValue; 8], usize),
    Heap(Vec<HostValue>),
}

impl ArgBuf {
    fn new(n: usize) -> Self {
        if n <= 8 { ArgBuf::Inline([HostValue::null(); 8], n) } else { ArgBuf::Heap(vec![HostValue::null(); n]) }
    }
    fn as_mut(&mut self) -> &mut [HostValue] {
        match self {
            ArgBuf::Inline(a, n) => &mut a[..*n],
            ArgBuf::Heap(v) => v,
        }
    }
}

/// The counted parts of one native call: `to(part)` charges the time since the last lap to `part`, `skip()` charges it to
/// nothing (the native's own run, which is the remainder). Free when the counters are off.
struct Lap<'s> {
    prof: Option<(Instant, &'s mut ExtStat)>,
}

impl<'s> Lap<'s> {
    fn new(prof: Option<(Instant, &'s mut ExtStat)>) -> Self {
        Self { prof }
    }
    fn on(&self) -> bool {
        self.prof.is_some()
    }
    fn to(&mut self, part: fn(&mut ExtStat) -> &mut u64) {
        if let Some((mark, st)) = self.prof.as_mut() {
            let now = Instant::now();
            *part(st) += now.duration_since(*mark).as_nanos() as u64;
            *mark = now;
        }
    }
    fn skip(&mut self) {
        if let Some((mark, _)) = self.prof.as_mut() {
            *mark = Instant::now();
        }
    }
    fn stat(&mut self) -> Option<&mut ExtStat> {
        self.prof.as_mut().map(|(_, st)| &mut **st)
    }
}

impl World {
    /// `BWORLD_HEAT_TRACE`: reads the traced turf's solid temperature through the `heat_turf_temperature` bind after the bind
    /// `name` ran, and prints a line when it changed or when the bind was handed the turf itself (a registration or a set).
    fn heat_trace_after(&mut self, vm: &mut Vm, name: &str, args: &[Value]) {
        let Some([x, y, z]) = self.ext.heat_trace else { return };
        let Some(turf) = self.turf_at(x, y, z) else { return };
        let Some(bind) = find_bind("heat_turf_temperature_ffi") else { return };
        let call = bind.call;
        let now = {
            let host = VgHost::new(self, vm, false);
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
        if self.ext.heat_trace_last.is_some() && now != self.ext.heat_trace_last && !self.ext.heat_trace_reported {
            self.ext.heat_trace_reported = true;
            self.heat_trace_report(vm, x, y, z);
        }
        if now != self.ext.heat_trace_last || named {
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
                self.ext.heat_trace_last,
                now,
                shown.join(", ")
            );
            self.ext.heat_trace_last = now;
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
            let host = VgHost::new(self, vm, false);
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
    /// The counters are on: callbacks are timed into `cb` and `dm` (count, ns).
    prof: bool,
    cb: Cell<(u64, u64)>,
    dm: Cell<(u64, u64)>,
}

impl<'a> VgHost<'a> {
    fn new(world: &'a mut World, vm: &'a mut Vm, prof: bool) -> Self {
        Self { world: RefCell::new(world), vm: RefCell::new(vm), prof, cb: Cell::new((0, 0)), dm: Cell::new((0, 0)) }
    }

    /// Runs one callback, timed into `into` when the counters are on.
    #[inline]
    fn timed<R>(&self, into: &Cell<(u64, u64)>, f: impl FnOnce() -> R) -> R {
        if !self.prof {
            return f();
        }
        let t = Instant::now();
        let r = f();
        let (n, ns) = into.get();
        into.set((n + 1, ns + ns_since(t)));
        r
    }
}

impl VgHost<'_> {
    fn intern(&self, text: &[u8]) -> u32 {
        let mut w = self.world.borrow_mut();
        if let Some(id) = w.ext.string_ids.get(text) {
            return *id;
        }
        let key: Text = text.into();
        Self::add_string(&mut w, key)
    }

    /// The id of a DM text: by its address when this very text crossed before, else by its bytes.
    fn intern_text(&self, text: &Text) -> u32 {
        let mut w = self.world.borrow_mut();
        let addr = std::sync::Arc::as_ptr(text) as *const u8 as usize;
        if let Some(&id) = w.ext.string_ptrs.get(&addr) {
            if w.ext.strings.get(id as usize).is_some_and(|s| std::sync::Arc::ptr_eq(s, text)) {
                return id;
            }
        }
        if let Some(id) = w.ext.string_ids.get(&**text) {
            return *id;
        }
        Self::add_string(&mut w, text.clone())
    }

    fn add_string(w: &mut World, key: Text) -> u32 {
        let id = w.ext.strings.len() as u32;
        w.ext.string_ptrs.insert(std::sync::Arc::as_ptr(&key) as *const u8 as usize, id);
        w.ext.strings.push(key.clone());
        w.ext.string_ids.insert(key, id);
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
            Value::Str(s) => HostValue::from_raw(HostType::String as u8, self.intern_text(s)),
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
            Value::Str(w.ext.strings.get(id as usize).cloned().ok_or_else(|| herr(format!("unknown string id {id}")))?)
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
        self.timed(&self.cb, || self.do_str_new(text))
    }
    fn str_get(&self, id: u32) -> Res<String> {
        self.timed(&self.cb, || self.do_str_get(id))
    }
    fn list_new(&self) -> Res<HostValue> {
        self.timed(&self.cb, || self.do_list_new())
    }
    fn list_len(&self, list: HostValue) -> Res<usize> {
        self.timed(&self.cb, || self.do_list_len(list))
    }
    fn list_read(&self, list: HostValue, key: HostValue) -> Res<HostValue> {
        self.timed(&self.cb, || self.do_list_read(list, key))
    }
    fn list_write(&self, list: HostValue, key: HostValue, value: HostValue) -> Res<()> {
        self.timed(&self.cb, || self.do_list_write(list, key, value))
    }
    fn list_set(&self, list: HostValue, values: &[HostValue]) -> Res<()> {
        self.timed(&self.cb, || self.do_list_set(list, values))
    }
    fn list_values(&self, list: HostValue) -> Res<Vec<HostValue>> {
        self.timed(&self.cb, || self.do_list_values(list))
    }
    fn var_read(&self, obj: HostValue, name: &str) -> Res<HostValue> {
        self.timed(&self.cb, || self.do_var_read(obj, name))
    }
    fn var_write(&self, obj: HostValue, name: &str, value: HostValue) -> Res<()> {
        self.timed(&self.cb, || self.do_var_write(obj, name, value))
    }
    fn call(&self, obj: HostValue, name: &str, args: &[HostValue]) -> Res<HostValue> {
        self.timed(&self.dm, || self.do_call(obj, name, args))
    }
    fn call_global(&self, name: &str, args: &[HostValue]) -> Res<HostValue> {
        self.timed(&self.dm, || self.do_call_global(name, args))
    }
    fn release(&self, value: HostValue) {
        self.do_release(value);
    }
    fn runtime_error(&self, message: &str) {
        self.timed(&self.cb, || self.do_runtime_error(message));
    }
}

impl VgHost<'_> {
    fn do_str_new(&self, text: &[u8]) -> Res<u32> {
        Ok(self.intern(text))
    }
    fn do_str_get(&self, id: u32) -> Res<String> {
        let w = self.world.borrow();
        w.ext.strings.get(id as usize).map(|s| String::from_utf8_lossy(s).into_owned()).ok_or_else(|| herr(format!("unknown string id {id}")))
    }
    fn do_list_new(&self) -> Res<HostValue> {
        let id = self.world.borrow_mut().lists.alloc_items(Vec::new());
        Ok(HostValue::from_raw(HostType::List as u8, id.0))
    }
    fn do_list_len(&self, list: HostValue) -> Res<usize> {
        let w = self.world.borrow();
        w.lists.get(rustydream_bvm::ListId(list.raw_bits())).map(|l| l.len()).ok_or(HostError::NotAList(list))
    }
    fn do_list_read(&self, list: HostValue, key: HostValue) -> Res<HostValue> {
        let k = self.to_value(key)?;
        let v = self.world.borrow().lists.index(rustydream_bvm::ListId(list.raw_bits()), &k).map_err(herr)?;
        self.to_host(&v)
    }
    fn do_list_write(&self, list: HostValue, key: HostValue, value: HostValue) -> Res<()> {
        let (k, v) = (self.to_value(key)?, self.to_value(value)?);
        self.world.borrow_mut().lists.set_index(rustydream_bvm::ListId(list.raw_bits()), &k, v).map_err(herr)
    }
    fn do_list_set(&self, list: HostValue, values: &[HostValue]) -> Res<()> {
        let vals = values.iter().map(|v| self.to_value(*v)).collect::<Res<Vec<_>>>()?;
        let mut w = self.world.borrow_mut();
        let mut l = w.lists.get_mut(rustydream_bvm::ListId(list.raw_bits())).ok_or(HostError::NotAList(list))?;
        let mut fresh = rustydream_bvm::DmList::from_items(vals);
        fresh.alist = l.alist;
        fresh.vars_of = l.vars_of;
        l.set_all(fresh);
        Ok(())
    }
    fn do_list_values(&self, list: HostValue) -> Res<Vec<HostValue>> {
        let items = {
            let w = self.world.borrow();
            w.lists.get(rustydream_bvm::ListId(list.raw_bits())).ok_or(HostError::NotAList(list))?.items.clone()
        };
        items.iter().map(|v| self.to_host(v)).collect()
    }
    fn do_var_read(&self, obj: HostValue, name: &str) -> Res<HostValue> {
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
    fn do_var_write(&self, obj: HostValue, name: &str, value: HostValue) -> Res<()> {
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
    fn do_call(&self, obj: HostValue, name: &str, args: &[HostValue]) -> Res<HostValue> {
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
    fn do_call_global(&self, name: &str, args: &[HostValue]) -> Res<HostValue> {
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
    fn do_release(&self, _value: HostValue) {}
    fn do_runtime_error(&self, message: &str) {
        self.world.borrow_mut().gap(format!("verdigris runtime error: {message}"));
    }
}

#[cfg(test)]
mod tests {
    use super::{ExtState, ExtTarget};

    fn state(trace: Option<&[&str]>) -> ExtState {
        let mut s = ExtState::from_env();
        s.trace = trace.map(|t| t.iter().map(|p| (*p).to_string()).collect());
        s
    }

    #[test]
    fn names_resolve_once_to_their_native() {
        let s = state(None);
        assert!(matches!(s.resolve("rust_g", "get_version"), ExtTarget::RustG { ref note, .. } if &**note == "note: rust-g call get_version"));
        assert!(matches!(s.resolve("librust_g64.so", "json_is_valid"), ExtTarget::RustG { sym, .. } if sym.name() == "json_is_valid"));
        assert!(matches!(s.resolve("rust_g", "no_such_symbol"), ExtTarget::Unknown { .. }));
        assert!(matches!(s.resolve("verdigris.dll", "byond:verdigris_abi_ffi"), ExtTarget::Verdigris { bind, traced: false } if bind.symbol == "verdigris_abi_ffi"));
        assert!(matches!(s.resolve("verdigris", "byond:no_such_bind_ffi"), ExtTarget::NoBind { ref name } if &**name == "no_such_bind_ffi"));
        assert!(matches!(s.resolve("other.dll", "f"), ExtTarget::Unknown { .. }));
    }

    #[test]
    fn ext_trace_is_decided_at_resolution() {
        let s = state(Some(&["abi", "zzz"]));
        assert!(matches!(s.resolve("verdigris", "byond:verdigris_abi_ffi"), ExtTarget::Verdigris { traced: true, .. }));
        let s = state(Some(&["zzz"]));
        assert!(matches!(s.resolve("verdigris", "byond:verdigris_abi_ffi"), ExtTarget::Verdigris { traced: false, .. }));
    }
}
