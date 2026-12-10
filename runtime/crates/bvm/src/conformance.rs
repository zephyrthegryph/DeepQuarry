//! Differential conformance corpus: the same snippets run by real DreamDaemon
//! (golden transcript) and by this interpreter.
//!
//! `runtime/conformance/snippets/*.dm` hold entry procs named `snip_<name>()`
//! that write their results with `world.log << x`. [`build`] writes one
//! project (the corpus plus a generated driver, `conf_main()`), compiles it with
//! `dmbc`, and [`run_bvm`] runs `conf_main()` on [`MemHost`]. DreamDaemon runs
//! the same `.dmb` through `world/New()` and its log is the golden transcript
//! (`runtime/tools/conformance_golden.sh`).
//!
//! Transcript shape (lines of `world.log`): `# byond V.B` header, then per
//! snippet `=== name`, its output lines (`!! text` for a runtime error that
//! escaped the entry proc), `=== end`, then `# end`. Lines starting with `#`
//! are comments for comparison.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use rustydream_image::{Operand, ProgramImage, TypeId};

use crate::{Host, HostResult, ListStore, Name, ObjId, Scheduler, Value, Vm};

/// A snippet entry proc found in the corpus.
#[derive(Clone, Debug)]
pub struct Snippet {
    pub name: String,
    pub file: String,
    /// Deciseconds the driver sleeps after the entry proc returns (`// conf-wait: N`).
    pub wait: u32,
}

/// `runtime/conformance` (the corpus, golden transcript and known differences).
pub fn conformance_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../conformance")
}

/// Every `snip_*` entry proc under `dir`, sorted by name.
pub fn collect(dir: &Path) -> Vec<Snippet> {
    let mut out = Vec::new();
    let mut files: Vec<_> = std::fs::read_dir(dir).expect("corpus dir").flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "dm")).collect();
    files.sort();
    for f in files {
        let text = std::fs::read_to_string(&f).unwrap();
        let file = f.file_name().unwrap().to_string_lossy().into_owned();
        let mut cur: Option<usize> = None;
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("/proc/snip_") {
                let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                out.push(Snippet { name, file: file.clone(), wait: 0 });
                cur = Some(out.len() - 1);
            } else if !line.starts_with(' ') && !line.starts_with('\t') && !line.trim().is_empty() {
                cur = None;
            } else if let (Some(i), Some(n)) = (cur, line.split("// conf-wait:").nth(1)) {
                out[i].wait = n.trim().parse().expect("conf-wait: N");
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    for w in out.windows(2) {
        assert!(w[0].name != w[1].name, "duplicate snippet {}", w[0].name);
    }
    out
}

/// DM wants tabs: each leading group of four spaces becomes one tab.
pub fn tabify(src: &str) -> String {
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

/// The generated driver: `/world/New()` for DreamDaemon, `conf_main()` for both.
pub fn driver(snips: &[Snippet]) -> String {
    let mut s = String::from(
        "/world/New()\n\t..()\n\tconf_main()\n\tdel(world)\n\
/proc/conf_err(e)\n\tif(istext(e) || isnum(e))\n\t\tworld.log << \"!! [e]\"\n\telse if(istype(e, /exception))\n\t\tworld.log << \"!! [e:name]\"\n\telse\n\t\tworld.log << \"!! thrown [e]\"\n\
/proc/conf_main()\n\tworld.log << \"# byond [world.byond_version].[world.byond_build]\"\n",
    );
    for sn in snips {
        s.push_str(&format!("\tworld.log << \"=== {}\"\n\ttry\n\t\tsnip_{}()\n\t\tsleep({})\n\tcatch(var/e)\n\t\tconf_err(e)\n\tworld.log << \"=== end\"\n", sn.name, sn.name, sn.wait));
    }
    s.push_str("\tworld.log << \"# end\"\n");
    s
}

pub fn dmbc() -> PathBuf {
    if let Ok(p) = std::env::var("DMBC_BIN") {
        return PathBuf::from(p);
    }
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    if let Ok(rd) = std::fs::read_dir("E:/fluff-cache/dmb-bin/v") {
        for e in rd.flatten() {
            let exe = e.path().join("dmbc.exe");
            if let Ok(m) = std::fs::metadata(&exe).and_then(|m| m.modified()) {
                if best.as_ref().is_none_or(|(t, _)| m > *t) {
                    best = Some((m, exe));
                }
            }
        }
    }
    best.map(|(_, p)| p).unwrap_or_else(|| PathBuf::from("dmbc"))
}

/// Write the corpus plus driver into `out` and compile it. Returns the `.dmb`.
pub fn build(corpus: &Path, out: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let snips = collect(corpus);
    let mut dme = String::new();
    let mut files: Vec<_> = snips.iter().map(|s| s.file.clone()).collect();
    files.sort();
    files.dedup();
    // Helper-only files hold no entry proc; include every corpus file.
    for e in std::fs::read_dir(corpus).map_err(|e| e.to_string())?.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if n.ends_with(".dm") && !files.contains(&n) {
            files.push(n);
        }
    }
    files.sort();
    for f in &files {
        let src = std::fs::read_to_string(corpus.join(f)).map_err(|e| e.to_string())?;
        std::fs::write(out.join(f), tabify(&src)).map_err(|e| e.to_string())?;
        dme.push_str(&format!("#include \"{f}\"\n"));
    }
    std::fs::write(out.join("conf_driver.dm"), driver(&snips)).map_err(|e| e.to_string())?;
    dme.push_str("#include \"conf_driver.dm\"\n");
    // A corpus that needs a map (the host corpus: turfs, areas, locate()) carries its `.dmm` files beside the snippets.
    // Resources it names (`'conf_icon.dmi'`) are copied too.
    let mut maps: Vec<String> = std::fs::read_dir(corpus).map_err(|e| e.to_string())?.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".dmm") || n.ends_with(".dmi")).collect();
    maps.sort();
    for m in &maps {
        std::fs::copy(corpus.join(m), out.join(m)).map_err(|e| e.to_string())?;
        if m.ends_with(".dmm") {
            dme.push_str(&format!("#include \"{m}\"\n"));
        }
    }
    std::fs::write(out.join("conf.dme"), dme).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(out.join("conf.dmb"));
    let o = Command::new(dmbc()).args(["compile", "conf.dme", "--no-daemon"]).current_dir(out).output().map_err(|e| format!("cannot run dmbc ({e}); set DMBC_BIN"))?;
    let dmb = out.join("conf.dmb");
    if !dmb.exists() {
        return Err(format!("dmbc failed:\n{}\n{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)));
    }
    Ok(dmb)
}

struct Obj {
    ty: Option<TypeId>,
    vars: HashMap<Vec<u8>, Value>,
}

/// An in-memory host: objects with variables, `world.log` capture.
pub struct MemHost {
    lists: ListStore,
    /// `new /file(path)`: a file reference (nothing is read).
    files: HashMap<ObjId, Vec<u8>>,
    /// In-memory savefiles: key to value, in write order.
    savefiles: HashMap<ObjId, Vec<(Vec<u8>, Value)>>,
    /// `S[key]` nodes: the savefile and the key.
    nodes: HashMap<ObjId, (ObjId, Vec<u8>)>,
    objs: Vec<Obj>,
    image: Arc<ProgramImage>,
    pub log: Vec<String>,
    now: f32,
}

impl MemHost {
    pub fn new(image: Arc<ProgramImage>) -> MemHost {
        let objs = vec![Obj { ty: None, vars: HashMap::new() }, Obj { ty: None, vars: HashMap::new() }];
        MemHost { lists: ListStore::new(), files: HashMap::new(), savefiles: HashMap::new(), nodes: HashMap::new(), objs, image, log: Vec::new(), now: 0.0 }
    }
    pub fn live_objects(&self) -> usize {
        self.objs.iter().skip(2).filter(|o| o.ty.is_some()).count()
    }
}

/// The generated bodies' helpers for the corpus test's host (`crate::aot::Ops`): only with the `conformance-aot` feature, which
/// `game-aot`'s corpus test turns on, so a normal build does not compile a helper table for a host it never runs bodies on.
#[cfg(feature = "conformance-aot")]
impl crate::aot::AotHost for MemHost {
    fn aot_ops() -> &'static crate::aot::Ops<MemHost> {
        static OPS: crate::aot::Ops<MemHost> = crate::aot_ops!(MemHost);
        &OPS
    }
}

impl Host for MemHost {
    fn aot_body(&self, vm: &Vm, proc: rustydream_image::ProcId) -> Option<crate::aot::NativeBody<Self>> {
        vm.aot_body::<Self>(proc)
    }

    fn is_file(&self, v: &Value) -> bool {
        matches!(v, Value::Obj(o) if self.files.contains_key(o))
    }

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
        if obj.0 == 0 {
            match name.text {
                b"log" => return Ok(Value::Obj(ObjId(1))),
                b"byond_version" => return Ok(Value::Num(516.0)),
                b"byond_build" => return Ok(Value::Num(0.0)),
                b"time" => return Ok(Value::Num(self.now)),
                b"timeofday" | b"realtime" => return Ok(Value::Num(1.0)),
                b"tick_lag" => return Ok(Value::Num(1.0)),
                _ => {}
            }
        }
        if name.text == b"dir" {
            if let Some(entries) = self.savefiles.get(&obj) {
                let keys: Vec<Value> = entries.iter().map(|(k, _)| Value::bytes(k)).collect();
                return Ok(Value::List(self.lists.alloc_items(keys)));
            }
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
    fn output(&mut self, target: &Value, value: &Value, text: &[u8]) -> HostResult<()> {
        if let Value::Obj(n) = target {
            if let Some((sf, key)) = self.nodes.get(n).cloned() {
                // `S["k"] << value`: lists are stored by value.
                let stored = match value {
                    Value::List(l) => Value::List(self.lists.copy(*l).ok_or("bad list")?),
                    v => v.clone(),
                };
                let entries = self.savefiles.entry(sf).or_default();
                match entries.iter_mut().find(|(k, _)| *k == key) {
                    Some(e) => e.1 = stored,
                    None => entries.push((key, stored)),
                }
                return Ok(());
            }
        }
        match target {
            Value::Obj(ObjId(0 | 1)) => {
                self.log.push(String::from_utf8_lossy(text).into_owned());
                Ok(())
            }
            other => Err(format!("output to {}", other.kind_name())),
        }
    }
    fn runtime_exception(&mut self, message: &str) -> Value {
        // `catch(var/exception/e)`: a /exception object whose name is the message.
        let ty = self.image.types.iter().position(|t| self.image.string(t.path) == b"/exception");
        match ty {
            Some(i) => {
                self.objs.push(Obj { ty: Some(TypeId(i as u32)), vars: HashMap::new() });
                let id = ObjId(self.objs.len() as u32 - 1);
                self.objs[id.0 as usize].vars.insert(b"name".to_vec(), Value::text(message));
                Value::Obj(id)
            }
            None => Value::text(message),
        }
    }
    fn set_clock(&mut self, now: f32) {
        self.now = now;
    }
    fn report_error(&mut self, message: &str) {
        self.log.push(format!("runtime error: {message}"));
    }
    fn call_parent(&mut self, src: &Value, name: &[u8], args: &[Value]) -> HostResult<Value> {
        // `new /exception("text")` (EXCEPTION()): the built-in New stores the value as the name.
        if let (Value::Obj(o), b"New", Some(v)) = (src, name, args.first()) {
            if let Some(obj) = self.objs.get_mut(o.0 as usize) {
                obj.vars.insert(b"name".to_vec(), v.clone());
            }
        }
        Ok(Value::Null)
    }
    fn new_prim(&mut self, prim: u8, args: &[Value]) -> HostResult<Option<Value>> {
        self.objs.push(Obj { ty: None, vars: HashMap::new() });
        let id = ObjId(self.objs.len() as u32 - 1);
        match prim {
            36 => {
                self.savefiles.insert(id, Vec::new());
            }
            39 => {
                self.files.insert(id, if let Some(Value::Str(p)) = args.first() { p.to_vec() } else { Vec::new() });
            }
            _ => return Ok(None),
        }
        Ok(Some(Value::Obj(id)))
    }
    fn builtin(&mut self, opcode: u32, args: &[Value], _operands: &[Operand]) -> HostResult<Value> {
        match (opcode, args) {
            // A headless world has no client to send a browser window or a resource to.
            (0x27 | 0xab, _) => Ok(Value::Null),
            // Libraries are not loaded by this host: every `call_ext()` target is missing (DreamDaemon's message on Windows).
            (0x116 | 0x117, _) => Err("The specified procedure could not be found.".into()),
            (0xb0, [Value::Obj(sf), Value::Str(key)]) if self.savefiles.contains_key(sf) => {
                self.objs.push(Obj { ty: None, vars: HashMap::new() });
                let n = ObjId(self.objs.len() as u32 - 1);
                self.nodes.insert(n, (*sf, key.to_vec()));
                Ok(Value::Obj(n))
            }
            (0xaf, [Value::Obj(n)]) if self.nodes.contains_key(n) => {
                let (sf, key) = self.nodes[n].clone();
                let v = self.savefiles.get(&sf).and_then(|e| e.iter().find(|(k, _)| *k == key)).map(|(_, v)| v.clone()).unwrap_or(Value::Null);
                Ok(match v {
                    Value::List(l) => Value::List(self.lists.copy(l).ok_or("bad list")?),
                    v => v,
                })
            }
            // image(icon, loc, icon_state, layer, dir)
            (0x61 | 0xd4, vals) => {
                let ty = self.image.types.iter().position(|t| self.image.string(t.path) == b"/image").ok_or("no /image type")?;
                let id = self.new_object(TypeId(ty as u32))?;
                for (name, v) in ["icon", "loc", "icon_state", "layer", "dir"].iter().zip(vals.iter()) {
                    self.objs[id.0 as usize].vars.insert(name.as_bytes().to_vec(), v.clone());
                }
                Ok(Value::Obj(id))
            }
            (0x10a, [Value::Str(p)]) => {
                for (i, t) in self.image.types.iter().enumerate() {
                    if self.image.string(t.path) == &p[..] {
                        return Ok(Value::Type { tag: 0x20, ty: TypeId(i as u32) });
                    }
                }
                Ok(Value::Null)
            }
            (0xa7, roots) => {
                // typesof(/a, /b): every type that is, or descends from, one of the paths.
                let mut out = Vec::new();
                for (i, _) in self.image.types.iter().enumerate() {
                    let mut cur = Some(TypeId(i as u32));
                    let mut hit = false;
                    while let Some(t) = cur {
                        if roots.iter().any(|r| matches!(r, Value::Type { ty, .. } if *ty == t)) {
                            hit = true;
                            break;
                        }
                        cur = self.image.types[t.index()].parent;
                    }
                    if hit {
                        out.push(Value::Type { tag: 0x20, ty: TypeId(i as u32) });
                    }
                }
                Ok(Value::List(self.lists.alloc_items(out)))
            }
            _ => Err(format!("mem host: opcode {opcode:#x} unsupported")),
        }
    }
}

/// Run `conf_main()` of a compiled corpus; returns the log lines it wrote.
pub fn run_bvm(dmb: &Path) -> Result<Vec<String>, String> {
    run_bvm_with(dmb, |_| {}, |_| {})
}

/// [`run_bvm`] with `setup` run on the interpreter first and `after` on it at the end (the generated-code corpus test installs
/// its bodies, then counts the frames they ran).
pub fn run_bvm_with(dmb: &Path, setup: impl FnOnce(&mut Vm), after: impl FnOnce(&Vm)) -> Result<Vec<String>, String> {
    let image = Arc::new(rustydream_image::from_dmb::from_dmb(dmb).map_err(|e| format!("from_dmb: {e:?}"))?);
    let mut vm = Vm::new(image.clone());
    setup(&mut vm);
    let mut host = MemHost::new(image);
    vm.run_global_init(&mut host).map_err(|e| format!("global init: {e}"))?;
    let proc = vm.find_global_proc(b"conf_main").ok_or("no conf_main")?;
    let mut sched = Scheduler::new();
    sched.call(&mut vm, &mut host, proc, Value::Null, vec![]).map_err(|e| format!("conf_main: {e}"))?;
    after(&vm);
    let text = host.log.join("\n");
    Ok(text.split('\n').map(str::to_string).collect())
}

/// Lines of a DreamDaemon log from the `# byond` header through `# end`.
pub fn extract_transcript(log: &str) -> Option<Vec<String>> {
    // DreamDaemon follows `runtime error: ...` with a `proc name:` line (and a stack for some errors); ours has none.
    let lines: Vec<&str> = log.lines().map(|l| l.trim_end_matches('\r')).filter(|l| !l.starts_with("proc name: ") && *l != "connected" && !l.starts_with("Logged in as ")).collect();
    // After a native library fails to load DreamDaemon logs one empty line of its own.
    let mut cleaned: Vec<&str> = Vec::with_capacity(lines.len());
    for l in lines {
        if l.is_empty() && cleaned.last().is_some_and(|p| p.ends_with("The specified procedure could not be found.")) {
            continue;
        }
        cleaned.push(l);
    }
    let lines = cleaned;
    let start = lines.iter().position(|l| l.starts_with("# byond "))?;
    let end = lines.iter().rposition(|l| *l == "# end")?;
    (end >= start).then(|| lines[start..=end].iter().map(|s| s.to_string()).collect())
}

/// Per-snippet output of a transcript, in order.
pub fn parse(lines: &[String]) -> BTreeMap<String, Vec<String>> {
    let mut out = BTreeMap::new();
    let mut cur: Option<(String, Vec<String>)> = None;
    for l in lines {
        if let Some(n) = l.strip_prefix("=== ") {
            if n == "end" {
                if let Some((name, body)) = cur.take() {
                    out.insert(name, body);
                }
            } else {
                cur = Some((n.to_string(), Vec::new()));
            }
        } else if let Some((_, body)) = cur.as_mut() {
            body.push(l.clone());
        }
    }
    out
}

/// One snippet whose output differs.
#[derive(Debug)]
pub struct Difference {
    pub name: String,
    pub golden: Option<Vec<String>>,
    pub got: Option<Vec<String>>,
}

pub fn diff(golden: &BTreeMap<String, Vec<String>>, got: &BTreeMap<String, Vec<String>>) -> Vec<Difference> {
    let mut names: Vec<&String> = golden.keys().chain(got.keys()).collect();
    names.sort();
    names.dedup();
    names
        .into_iter()
        .filter(|n| golden.get(*n) != got.get(*n))
        .map(|n| Difference { name: n.clone(), golden: golden.get(n).cloned(), got: got.get(n).cloned() })
        .collect()
}

/// Names listed as `## <name>` headings in `known_differences.md`.
pub fn known_differences(text: &str) -> Vec<String> {
    text.lines().filter_map(|l| l.strip_prefix("## ")).map(|s| s.trim().to_string()).collect()
}
