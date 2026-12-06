//! Snippet harness: compile DM with the repo's `dmbc`, load the `.dmb`
//! through `rustydream-image`, run a global proc on an in-memory host.
#![allow(dead_code)]

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use rustydream_bvm::{Host, HostResult, ListStore, Name, ObjId, Scheduler, Value, Vm};
use rustydream_image::{ProgramImage, TypeId};

static COMPILE_LOCK: Mutex<()> = Mutex::new(());
static COUNTER: AtomicU32 = AtomicU32::new(0);

fn dmbc() -> PathBuf {
    if let Ok(p) = std::env::var("DMBC_BIN") {
        return PathBuf::from(p);
    }
    for c in ["E:/fluff-cache/dmb-bin/current/dmbc.exe", "E:/fluff-cache/dmb-bin/current/dmbc"] {
        if std::path::Path::new(c).exists() {
            return PathBuf::from(c);
        }
    }
    // Newest published compiler under the shared cache.
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    if let Ok(rd) = std::fs::read_dir("E:/fluff-cache/dmb-bin/v") {
        for e in rd.flatten() {
            let exe = e.path().join("dmbc.exe");
            if let Ok(m) = std::fs::metadata(&exe).and_then(|m| m.modified()) {
                if best.as_ref().map_or(true, |(t, _)| m > *t) {
                    best = Some((m, exe));
                }
            }
        }
    }
    best.map(|(_, p)| p).unwrap_or_else(|| PathBuf::from("dmbc"))
}

/// Compile a DM snippet (one thread at a time: the machine allows few compiles).
pub fn compile(src: &str) -> Arc<ProgramImage> {
    let dir = std::env::temp_dir().join(format!("bvm-snip-{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::SeqCst)));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("t.dm"), tabify(src)).unwrap();
    std::fs::write(dir.join("t.dme"), "#include \"t.dm\"\n").unwrap();
    let out = {
        let _g = COMPILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        Command::new(dmbc())
            .args(["compile", "t.dme", "--no-daemon"])
            .current_dir(&dir)
            .output()
            .unwrap_or_else(|e| panic!("cannot run dmbc ({e}); set DMBC_BIN"))
    };
    let dmb = dir.join("t.dmb");
    if !dmb.exists() {
        panic!(
            "dmbc failed for snippet:\n{src}\n{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let image = rustydream_image::from_dmb::from_dmb(&dmb).unwrap_or_else(|e| panic!("from_dmb: {e:?}"));
    let _ = std::fs::remove_dir_all(&dir);
    Arc::new(image)
}

/// DM wants tabs: each leading group of four spaces becomes one tab.
fn tabify(src: &str) -> String {
    let mut out = String::new();
    for line in src.lines() {
        let trimmed = line.trim_start_matches(' ');
        let lead = line.len() - trimmed.len();
        for _ in 0..lead / 4 {
            out.push('\t');
        }
        out.push_str(trimmed);
        out.push('\n');
    }
    out
}

/// Compile once per test binary: `snippets!(IMG, SRC)` style helper.
pub fn shared(cell: &'static std::sync::OnceLock<Arc<ProgramImage>>, src: &str) -> Arc<ProgramImage> {
    cell.get_or_init(|| compile(src)).clone()
}

struct Obj {
    ty: Option<TypeId>,
    vars: HashMap<Vec<u8>, Value>,
}

/// A minimal in-memory host: objects with variables, `world.log` capture.
pub struct TestHost {
    lists: ListStore,
    objs: Vec<Obj>,
    image: Arc<ProgramImage>,
    pub log: Vec<String>,
}

impl TestHost {
    pub fn new(image: Arc<ProgramImage>) -> TestHost {
        let objs = vec![Obj { ty: None, vars: HashMap::new() }, Obj { ty: None, vars: HashMap::new() }];
        TestHost { lists: ListStore::new(), objs, image, log: Vec::new() }
    }
    pub fn live_objects(&self) -> usize {
        self.objs.iter().skip(2).filter(|o| o.ty.is_some()).count()
    }
}

impl Host for TestHost {
    fn lists(&mut self) -> &mut ListStore {
        &mut self.lists
    }
    fn world(&self) -> ObjId {
        ObjId(0)
    }
    fn type_of(&self, obj: ObjId) -> Option<TypeId> {
        self.objs.get(obj.0 as usize).and_then(|o| o.ty)
    }
    fn new_object(&mut self, ty: TypeId) -> HostResult<ObjId> {
        self.objs.push(Obj { ty: Some(ty), vars: HashMap::new() });
        Ok(ObjId(self.objs.len() as u32 - 1))
    }
    fn delete_object(&mut self, obj: ObjId) -> HostResult<()> {
        if let Some(o) = self.objs.get_mut(obj.0 as usize) {
            o.ty = None;
            o.vars.clear();
        }
        Ok(())
    }
    fn get_var(&mut self, obj: ObjId, name: Name<'_>) -> HostResult<Value> {
        if obj.0 == 0 && name.text == b"log" {
            return Ok(Value::Obj(ObjId(1)));
        }
        let o = self.objs.get(obj.0 as usize).ok_or("bad object")?;
        if name.text == b"type" {
            if let Some(ty) = o.ty {
                return Ok(Value::Type { tag: 0x20, ty });
            }
        }
        Ok(o.vars.get(name.text).cloned().unwrap_or(Value::Null))
    }
    fn set_var(&mut self, obj: ObjId, name: Name<'_>, value: Value) -> HostResult<()> {
        let o = self.objs.get_mut(obj.0 as usize).ok_or("bad object")?;
        o.vars.insert(name.text.to_vec(), value);
        Ok(())
    }
    fn obj_text(&mut self, obj: ObjId) -> Vec<u8> {
        let o = &self.objs[obj.0 as usize];
        if let Some(Value::Str(s)) = o.vars.get(&b"name"[..]) {
            return s.to_vec();
        }
        match o.ty {
            Some(t) => self.image.string(self.image.types[t.index()].path).to_vec(),
            None => b"world".to_vec(),
        }
    }
    fn output(&mut self, target: &Value, _value: &Value, text: &[u8]) -> HostResult<()> {
        match target {
            Value::Obj(ObjId(0 | 1)) => {
                self.log.push(String::from_utf8_lossy(text).into_owned());
                Ok(())
            }
            other => Err(format!("output to {}", other.kind_name())),
        }
    }
    fn builtin(&mut self, opcode: u32, args: &[Value], _operands: &[rustydream_image::Operand]) -> HostResult<Value> {
        match (opcode, args) {
            (0x10a, [Value::Str(p)]) => {
                for (i, t) in self.image.types.iter().enumerate() {
                    if self.image.string(t.path) == &p[..] {
                        return Ok(Value::Type { tag: 0x20, ty: TypeId(i as u32) });
                    }
                }
                Ok(Value::Null)
            }
            _ => Err(format!("test host: opcode {opcode:#x} unsupported")),
        }
    }
}

pub struct Out {
    pub ret: Value,
    pub log: Vec<String>,
    pub vm: Vm,
    pub host: TestHost,
}

/// Compile `src`, run global proc `name` with `args`, let spawned work finish.
pub fn run(src: &str, name: &str, args: Vec<Value>) -> Out {
    run_image(compile(src), name, args)
}

pub fn run_image(image: Arc<ProgramImage>, name: &str, args: Vec<Value>) -> Out {
    let mut vm = Vm::new(image.clone());
    let mut host = TestHost::new(image);
    vm.run_global_init(&mut host).unwrap_or_else(|e| panic!("global init: {e}"));
    let proc = vm.find_global_proc(name.as_bytes()).unwrap_or_else(|| panic!("no global proc {name}"));
    let mut sched = Scheduler::new();
    let ret = sched.call(&mut vm, &mut host, proc, Value::Null, args).unwrap_or_else(|e| panic!("run: {e}"));
    sched.drain(&mut vm, &mut host).unwrap_or_else(|e| panic!("drain: {e}"));
    let log = host.log.clone();
    Out { ret, log, vm, host }
}

pub fn num(v: &Value) -> f32 {
    match v {
        Value::Num(n) => *n,
        Value::Null => 0.0,
        other => panic!("expected a number, got {other:?}"),
    }
}

pub fn text(v: &Value) -> String {
    match v {
        Value::Str(s) => String::from_utf8_lossy(s).into_owned(),
        other => panic!("expected text, got {other:?}"),
    }
}

/// `proc` returns a number.
pub fn ret_num(src: &str, proc: &str, args: Vec<Value>, want: f32) {
    let o = run(src, proc, args);
    assert_eq!(num(&o.ret), want, "{proc}() in\n{src}");
}

/// `proc` returns text.
pub fn ret_text(src: &str, proc: &str, args: Vec<Value>, want: &str) {
    let o = run(src, proc, args);
    assert_eq!(text(&o.ret), want, "{proc}() in\n{src}");
}

/// The lines `world.log << x` wrote.
pub fn log_of(src: &str, proc: &str) -> Vec<String> {
    run(src, proc, vec![]).log
}

pub fn n(x: f32) -> Value {
    Value::Num(x)
}

/// Run `name` in a shared image and compare the returned number.
pub fn img_num(image: &Arc<ProgramImage>, name: &str, args: Vec<Value>, want: f32) {
    let o = run_image(image.clone(), name, args);
    assert_eq!(num(&o.ret), want, "{name}()");
}

pub fn img_text(image: &Arc<ProgramImage>, name: &str, args: Vec<Value>, want: &str) {
    let o = run_image(image.clone(), name, args);
    assert_eq!(text(&o.ret), want, "{name}()");
}

pub fn img_log(image: &Arc<ProgramImage>, name: &str) -> Vec<String> {
    run_image(image.clone(), name, vec![]).log
}

/// `suite!(img, SRC)`: `img()` compiles `SRC` once per test binary.
#[allow(unused_macros)]
macro_rules! suite {
    ($img:ident, $src:expr) => {
        fn $img() -> std::sync::Arc<rustydream_image::ProgramImage> {
            static CELL: std::sync::OnceLock<std::sync::Arc<rustydream_image::ProgramImage>> = std::sync::OnceLock::new();
            crate::common::shared(&CELL, $src)
        }
    };
}

/// `num_tests!(img; name: "proc"(args) => want; ...)`.
#[allow(unused_macros)]
macro_rules! num_tests {
    ($img:ident; $( $(#[$m:meta])* $name:ident : $proc:literal ( $($arg:expr),* ) => $want:expr ; )*) => {
        $( $(#[$m])* #[test] fn $name() { crate::common::img_num(&$img(), $proc, vec![$(crate::common::n($arg)),*], $want) } )*
    };
}

/// `text_tests!(img; name: "proc" => "want"; ...)`.
#[allow(unused_macros)]
macro_rules! text_tests {
    ($img:ident; $( $(#[$m:meta])* $name:ident : $proc:literal => $want:expr ; )*) => {
        $( $(#[$m])* #[test] fn $name() { crate::common::img_text(&$img(), $proc, vec![], $want) } )*
    };
}
