//! Canonical comparison of two [`ProgramImage`]s.
//!
//! The two producers number tables differently (ids are image-local) and keep
//! different table orders, so images are compared by what the ids stand for:
//!
//! * a type is named by its path;
//! * a proc is named by where it is reached from: the type's proc, verb or
//!   initializer list slot, the world's lists, an instance's initializer, a
//!   parameter's source proc, or (for a proc only another proc names) the
//!   referring proc plus the order of reference; a proc nothing names is keyed
//!   by a content hash;
//! * a global is numbered by its first use while walking the procs in key order
//!   (unused ones follow, sorted by name, flags and default);
//! * an instance is numbered by its first use in the map grid (unplaced ones
//!   follow, sorted by kind, type and initializer shape);
//! * a string is its bytes, a resource is its `(id, kind)`.
//!
//! Instruction streams are compared after every id is resolved to such a
//! symbol. Order that the program can observe is kept: the order of a type's
//! proc/verb lists, of the grid runs and objects, of the world's proc list and
//! of the instructions. What is deliberately not compared, each with its reason:
//!
//! * the string table itself (a `.dmb` carries engine strings that no field or
//!   instruction reaches; every reachable string is compared where it is used);
//! * numeric `Hidden` initializer tokens (they only identify equal initializer
//!   expressions; compared as the single word `hidden`).
//!
//! The order of the type table is compared as its own category (`type_order`).

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};

use crate::code::*;
use crate::ids::*;
use crate::model::*;
use crate::ProgramImage;

/// One compared category.
#[derive(Debug, Default)]
pub struct Category {
    pub name: String,
    pub in_a: usize,
    pub in_b: usize,
    pub only_a: usize,
    pub only_b: usize,
    pub different: usize,
    /// The first differences, rendered for people.
    pub samples: Vec<String>,
}

impl Category {
    pub fn total(&self) -> usize {
        self.only_a + self.only_b + self.different
    }
}

#[derive(Debug, Default)]
pub struct DiffReport {
    pub categories: Vec<Category>,
}

impl DiffReport {
    pub fn total(&self) -> usize {
        self.categories.iter().map(Category::total).sum()
    }
}

fn esc(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => format!("{text:?}"),
        Err(_) => {
            let mut out = String::from("b\"");
            for b in bytes {
                if b.is_ascii_graphic() || *b == b' ' {
                    out.push(*b as char);
                } else {
                    out.push_str(&format!("\\x{b:02x}"));
                }
            }
            out.push('"');
            out
        }
    }
}

struct Canon<'a> {
    img: &'a ProgramImage,
    type_key: Vec<String>,
    proc_key: Vec<String>,
    glob_no: Vec<u32>,
    inst_no: Vec<u32>,
}

fn hash_of(text: &str) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

impl<'a> Canon<'a> {
    fn s(&self, id: StrId) -> String {
        esc(self.img.string(id))
    }
    fn so(&self, id: Option<StrId>) -> String {
        id.map_or("-".into(), |id| self.s(id))
    }
    fn ty(&self, id: TypeId) -> &str {
        &self.type_key[id.index()]
    }
    fn tyo(&self, id: Option<TypeId>) -> String {
        id.map_or("-".into(), |id| self.ty(id).to_string())
    }
    fn res(&self, id: ResId) -> String {
        let r = &self.img.resources[id.index()];
        format!("res({},{})", r.id, r.kind)
    }
    fn reso(&self, id: Option<ResId>) -> String {
        id.map_or("-".into(), |id| self.res(id))
    }
    fn proc(&self, id: ProcId) -> &str {
        &self.proc_key[id.index()]
    }
    fn proco(&self, id: Option<ProcId>) -> String {
        id.map_or("-".into(), |id| self.proc(id).to_string())
    }
    fn glob(&self, id: GlobalId) -> String {
        format!("g{}:{}", self.glob_no[id.index()], self.s(self.img.globals[id.index()].name))
    }
    fn inst(&self, id: InstId) -> String {
        format!("i{}", self.inst_no[id.index()])
    }
    fn insto(&self, id: Option<InstId>) -> String {
        id.map_or("-".into(), |id| self.inst(id))
    }

    fn konst(&self, c: &Const) -> String {
        match c {
            Const::Null => "null".into(),
            Const::Number(bits) => format!("n{bits:#x}"),
            Const::Str(s) => format!("s{}", self.s(*s)),
            Const::Resource(r) => self.res(*r),
            Const::Type { tag, ty } => format!("t{tag}:{}", self.ty(*ty)),
            Const::Primitive(tag) => format!("prim{tag}"),
            Const::Proc(p) => format!("proc:{}", self.proc(*p)),
            Const::Instance(i) => self.inst(*i),
            Const::Hidden(_) => "hidden".into(),
            Const::GlobalVars(n) => format!("globalvars{n}"),
        }
    }

    fn value(&self, v: &Value) -> String {
        let mut out = self.konst(&v.constant);
        if v.tag_hi != 0 || v.data_hi != 0 {
            out.push_str(&format!("+hi{:#x}/{:#x}", v.tag_hi, v.data_hi));
        }
        out
    }

    fn var(&self, v: &VarRef) -> String {
        match v {
            VarRef::Field(s) => format!("field({})", self.s(*s)),
            VarRef::Usr => "usr".into(),
            VarRef::Src => "src".into(),
            VarRef::Args => "args".into(),
            VarRef::Dot => "dot".into(),
            VarRef::Cache => "cache".into(),
            VarRef::CacheKey => "cachekey".into(),
            VarRef::CacheIndex => "cacheindex".into(),
            VarRef::World => "world".into(),
            VarRef::Caller => "caller".into(),
            VarRef::Callee => "callee".into(),
            VarRef::Null => "nullvar".into(),
            VarRef::Arg(n) => format!("arg{n}"),
            VarRef::Local(n) => format!("local{n}"),
            VarRef::Global(g) => format!("global({})", self.glob(*g)),
            VarRef::SetCache(a, b) => format!("setcache({},{})", self.var(a), self.var(b)),
            VarRef::Initial(x) => format!("initial({})", self.var(x)),
            VarRef::IsSaved(x) => format!("issaved({})", self.var(x)),
            VarRef::DynamicProc(s) => format!("dynproc({})", self.s(*s)),
            VarRef::DynamicVerb(s) => format!("dynverb({})", self.s(*s)),
            VarRef::StaticProc(p) => format!("staticproc({})", self.proc(*p)),
            VarRef::StaticVerb(p) => format!("staticverb({})", self.proc(*p)),
        }
    }

    fn operand(&self, o: &Operand) -> String {
        match o {
            Operand::Word(w) => format!("{w}"),
            Operand::Str(s) => format!("str({})", self.s(*s)),
            Operand::Proc(p) => format!("procref({})", self.proc(*p)),
            Operand::Target(t) => format!("->{t}"),
            Operand::Value(v) => format!("val({})", self.value(v)),
            Operand::Var(v) => format!("var({})", self.var(v)),
            Operand::Switch { cases, default } => {
                let cs: Vec<String> = cases.iter().map(|(v, t)| format!("{}->{t}", self.value(v))).collect();
                format!("switch[{}]else->{default}", cs.join(","))
            }
            Operand::PickSwitch { cases, default } => {
                let cs: Vec<String> = cases.iter().map(|(p, t)| format!("{p}->{t}")).collect();
                format!("pickswitch[{}]else->{default}", cs.join(","))
            }
            Operand::RangeSwitch { ranges, exact, default } => {
                let rs: Vec<String> =
                    ranges.iter().map(|(a, b, t)| format!("{}..{}->{t}", self.value(a), self.value(b))).collect();
                let es: Vec<String> = exact.iter().map(|(v, t)| format!("{}->{t}", self.value(v))).collect();
                format!("rangeswitch[{}|{}]else->{default}", rs.join(","), es.join(","))
            }
            Operand::PickProb(ts) => format!("pickprob{ts:?}"),
        }
    }

    fn insn(&self, i: &Insn) -> String {
        let ops: Vec<String> = i.operands.iter().map(|o| self.operand(o)).collect();
        format!("{:#04x} {}", i.opcode, ops.join(" "))
    }

    fn proc_head(&self, p: &ProcDef) -> String {
        let owner = match p.owner {
            ProcOwner::Global => "global".to_string(),
            ProcOwner::Type(t) => format!("type {}", self.ty(t)),
            ProcOwner::Generated => "generated".to_string(),
        };
        let params: Vec<String> = p
            .params
            .iter()
            .map(|a| {
                format!(
                    "{}={} flags={:#x} src={:#x} srcproc={}",
                    self.s(a.name),
                    self.konst(&a.default),
                    a.type_flags,
                    a.value_source,
                    self.proco(a.source_proc)
                )
            })
            .collect();
        let locals: Vec<String> =
            p.locals.iter().map(|l| format!("{}={}", self.s(l.name), self.konst(&l.default))).collect();
        let source = p.source.map_or("-".into(), |s| format!("{}:{}", self.s(s.file), s.line));
        format!(
            "owner={owner} verb={} path={} name={} desc={} category={} src={}/{} flags={:#x}/{:?} params=[{}] locals=[{}] source={source}",
            p.is_verb,
            self.so(p.path),
            self.so(p.name),
            self.so(p.desc),
            self.so(p.category),
            p.src_kind,
            p.src_param,
            p.flags_compact,
            p.flags_extended,
            params.join("; "),
            locals.join("; "),
        )
    }

    fn proc_code_lines(&self, p: &ProcDef) -> Vec<String> {
        p.code.iter().map(|i| self.insn(i)).collect()
    }
}

/// Visit every proc, global and instance reference of an instruction in order.
fn visit_refs(
    insn: &Insn,
    procs: &mut impl FnMut(ProcId),
    globals: &mut impl FnMut(GlobalId),
    insts: &mut impl FnMut(InstId),
) {
    fn konst(c: &Const, procs: &mut impl FnMut(ProcId), insts: &mut impl FnMut(InstId)) {
        match c {
            Const::Proc(p) => procs(*p),
            Const::Instance(i) => insts(*i),
            _ => {}
        }
    }
    fn var(v: &VarRef, procs: &mut impl FnMut(ProcId), globals: &mut impl FnMut(GlobalId)) {
        match v {
            VarRef::Global(g) => globals(*g),
            VarRef::SetCache(a, b) => {
                var(a, procs, globals);
                var(b, procs, globals);
            }
            VarRef::Initial(x) | VarRef::IsSaved(x) => var(x, procs, globals),
            VarRef::StaticProc(p) | VarRef::StaticVerb(p) => procs(*p),
            _ => {}
        }
    }
    for o in &insn.operands {
        match o {
            Operand::Proc(p) => procs(*p),
            Operand::Value(v) => konst(&v.constant, procs, insts),
            Operand::Var(v) => var(v, procs, globals),
            Operand::Switch { cases, .. } => cases.iter().for_each(|(v, _)| konst(&v.constant, procs, insts)),
            Operand::RangeSwitch { ranges, exact, .. } => {
                for (a, b, _) in ranges {
                    konst(&a.constant, procs, insts);
                    konst(&b.constant, procs, insts);
                }
                exact.iter().for_each(|(v, _)| konst(&v.constant, procs, insts));
            }
            _ => {}
        }
    }
}

fn code_shape(code: &[Insn]) -> String {
    let ops: Vec<String> = code.iter().map(|i| format!("{:#x}/{}", i.opcode, i.operands.len())).collect();
    format!("{}:{:016x}", code.len(), hash_of(&ops.join(",")))
}

fn build(img: &ProgramImage) -> Canon<'_> {
    let mut c = Canon {
        img,
        type_key: Vec::new(),
        proc_key: vec![String::new(); img.procs.len()],
        glob_no: vec![u32::MAX; img.globals.len()],
        inst_no: vec![u32::MAX; img.instances.len()],
    };
    // Types: the path (a repeat gets its position, so a duplicate shows up as a difference).
    let mut seen: HashMap<Vec<u8>, usize> = HashMap::new();
    for t in &img.types {
        let path = img.string(t.path).to_vec();
        let n = seen.entry(path.clone()).or_insert(0);
        let text = String::from_utf8_lossy(&path).into_owned();
        c.type_key.push(if *n == 0 { text } else { format!("{text}#{n}") });
        *n += 1;
    }

    // Instances: first use in the map grid.
    let mut next = 0u32;
    let mut number = |c: &mut Canon, i: InstId| {
        if c.inst_no[i.index()] == u32::MAX {
            c.inst_no[i.index()] = next;
            next += 1;
        }
    };
    for run in &img.map.runs {
        for i in [run.turf, run.area].into_iter().flatten() {
            number(&mut c, i);
        }
        if let Some(contents) = run.contents {
            for &i in &img.map.contents[contents.index()] {
                number(&mut c, i);
            }
        }
    }
    for o in &img.map.objects {
        number(&mut c, o.instance);
    }
    // Unplaced instances: by kind, type and the shape of their initializer.
    let mut rest: Vec<(String, usize)> = (0..img.instances.len())
        .filter(|&i| c.inst_no[i] == u32::MAX)
        .map(|i| {
            let inst = &img.instances[i];
            let shape = inst.init.map_or("-".to_string(), |p| code_shape(&img.procs[p.index()].code));
            (format!("{}|{}|{shape}", inst.kind, c.type_key[inst.ty.index()]), i)
        })
        .collect();
    rest.sort();
    for (_, i) in rest {
        c.inst_no[i] = next;
        next += 1;
    }

    // Procs: keyed by the place they are reached from.
    let mut queue: VecDeque<usize> = VecDeque::new();
    let mut roots: Vec<(String, usize)> = Vec::new();
    for (ti, t) in img.types.iter().enumerate() {
        let k = &c.type_key[ti];
        for (n, p) in t.procs.iter().enumerate() {
            roots.push((format!("T:{k}:proc[{n}]"), p.index()));
        }
        for (n, p) in t.verbs.iter().enumerate() {
            roots.push((format!("T:{k}:verb[{n}]"), p.index()));
        }
        if let Some(p) = t.initializer {
            roots.push((format!("T:{k}:init"), p.index()));
        }
    }
    for (n, p) in img.world.global_procs.iter().enumerate() {
        roots.push((format!("W:proc[{n}]"), p.index()));
    }
    if let Some(p) = img.world.global_init {
        roots.push(("W:init".into(), p.index()));
    }
    for (n, i) in img.instances.iter().enumerate() {
        if let Some(p) = i.init {
            roots.push((format!("I:{}:init", c.inst_no[n]), p.index()));
        }
    }
    roots.sort();
    for (key, p) in roots {
        if c.proc_key[p].is_empty() {
            c.proc_key[p] = key;
            queue.push_back(p);
        } else {
            // Named from two places: both names stay in the key so the sharing is part of the comparison.
            c.proc_key[p].push('|');
            c.proc_key[p].push_str(&key);
        }
    }
    while let Some(p) = queue.pop_front() {
        let key = c.proc_key[p].clone();
        let def = &img.procs[p];
        let mut found: Vec<(String, usize)> = Vec::new();
        for (n, a) in def.params.iter().enumerate() {
            if let Some(s) = a.source_proc {
                found.push((format!("{key}:param[{n}].src"), s.index()));
            }
        }
        let mut seen_refs: HashSet<usize> = HashSet::new();
        let mut refs: Vec<usize> = Vec::new();
        for insn in &def.code {
            visit_refs(
                insn,
                &mut |p| {
                    if seen_refs.insert(p.index()) {
                        refs.push(p.index());
                    }
                },
                &mut |_| {},
                &mut |_| {},
            );
        }
        for (n, r) in refs.into_iter().enumerate() {
            found.push((format!("{key}:ref[{n}]"), r));
        }
        for (k, p) in found {
            if c.proc_key[p].is_empty() {
                c.proc_key[p] = k;
                queue.push_back(p);
            }
        }
    }
    // Procs nothing names: by content.
    let mut unnamed: Vec<(String, usize)> = Vec::new();
    for (i, def) in img.procs.iter().enumerate() {
        if c.proc_key[i].is_empty() {
            unnamed.push((format!("U:{}:{}", code_shape(&def.code), def.params.len()), i));
        }
    }
    unnamed.sort();
    let mut counts: HashMap<String, u32> = HashMap::new();
    for (k, i) in unnamed {
        let n = counts.entry(k.clone()).or_insert(0);
        c.proc_key[i] = format!("{k}#{n}");
        *n += 1;
    }

    // Globals: first use walking procs in key order.
    let mut order: Vec<usize> = (0..img.procs.len()).collect();
    order.sort_by(|&a, &b| c.proc_key[a].cmp(&c.proc_key[b]));
    let mut next_global = 0u32;
    for &p in &order {
        for insn in &img.procs[p].code {
            visit_refs(
                insn,
                &mut |_| {},
                &mut |g| {
                    if c.glob_no[g.index()] == u32::MAX {
                        c.glob_no[g.index()] = next_global;
                        next_global += 1;
                    }
                },
                &mut |_| {},
            );
        }
    }
    let mut unused: Vec<(String, usize)> = (0..img.globals.len())
        .filter(|&g| c.glob_no[g] == u32::MAX)
        .map(|g| {
            let d = &img.globals[g];
            (format!("{}|{}|{:?}", esc(img.string(d.name)), d.flags, d.default), g)
        })
        .collect();
    unused.sort();
    for (_, g) in unused {
        c.glob_no[g] = next_global;
        next_global += 1;
    }
    c
}

type Entries = BTreeMap<String, String>;

struct Sections {
    names: Vec<&'static str>,
    map: BTreeMap<&'static str, Entries>,
}

impl Sections {
    fn new() -> Self {
        Self { names: Vec::new(), map: BTreeMap::new() }
    }
    fn put(&mut self, section: &'static str, key: String, value: String) {
        if !self.names.contains(&section) {
            self.names.push(section);
        }
        let entries = self.map.entry(section).or_default();
        if entries.contains_key(&key) {
            let n = entries.len();
            entries.insert(format!("{key}#dup{n}"), "duplicate key".into());
        } else {
            entries.insert(key, value);
        }
    }
}

fn join<T>(items: impl Iterator<Item = T>, f: impl Fn(T) -> String, sep: &str) -> String {
    items.map(f).collect::<Vec<_>>().join(sep)
}

fn sections(c: &Canon) -> Sections {
    let img = c.img;
    let mut out = Sections::new();
    let h = &img.header;
    out.put("header", "executor_line".into(), format!("{:?}", h.executor_line.as_ref().map(|b| esc(b))));
    out.put("header", "version_line".into(), esc(&h.version_line));
    out.put("header", "compatibility_line".into(), esc(&h.compatibility_line));
    out.put("header", "flags".into(), format!("{:#x}/{:?}", h.flags, h.extended_flags));

    out.put("type_order", "order".into(), c.type_key.join("\n"));
    for (i, t) in img.types.iter().enumerate() {
        let k = &c.type_key[i];
        let mut f = |field: &str, v: String| out.put("types", format!("{k}.{field}"), v);
        f("exists", "yes".into());
        f("parent", c.tyo(t.parent));
        f("name", c.so(t.name));
        f("desc", c.so(t.desc));
        f("icon", c.reso(t.icon));
        f("icon_state", c.so(t.icon_state));
        f("text", c.so(t.text));
        f("maptext", c.so(t.maptext));
        f("maptext_geometry", format!("{:?}", t.maptext_geometry));
        f("suffix", c.so(t.suffix));
        f("dir", t.dir.to_string());
        f("interface", format!("{}/{:?}", t.interface, t.interface_ext));
        f("flags", format!("{:#x}", t.flags));
        f("layer_bits", format!("{:#x}", t.layer_bits));
        f("transform", format!("{}/{:?}", t.transform_flag, t.transform));
        f("color_matrix", format!("{}/{:?}", t.color_matrix_flag, t.color_matrix));
        f("procs", join(t.procs.iter(), |p| c.proc(*p).to_string(), ","));
        f("verbs", join(t.verbs.iter(), |p| c.proc(*p).to_string(), ","));
        f("initializer", c.proco(t.initializer));
        f("var_decls", join(t.var_decls.iter(), |d| format!("{}:{:#x}={}", c.s(d.name), d.flags, c.konst(&d.default)), ";"));
        f("var_defaults", join(t.var_defaults.iter(), |(n, v)| format!("{}={}", c.s(*n), c.konst(v)), ";"));
        f("builtin_overrides", join(t.builtin_overrides.iter(), |(n, v)| format!("{}={}", c.s(*n), c.konst(v)), ";"));
        f("mob", t.mob.map_or("-".into(), |m| format!("{}/{}/{:?}", c.so(m.key), m.sight, m.extended_sight)));
    }

    let mut procs: Vec<usize> = (0..img.procs.len()).collect();
    procs.sort_by(|&a, &b| c.proc_key[a].cmp(&c.proc_key[b]));
    for p in procs {
        let def = &img.procs[p];
        let k = c.proc_key[p].clone();
        out.put("proc_set", k.clone(), "yes".into());
        out.put("proc_head", k.clone(), c.proc_head(def));
        let lines = c.proc_code_lines(def);
        out.put("proc_code", k, format!("{} insns {:016x}", lines.len(), hash_of(&lines.join("\n"))));
    }

    let mut globals: Vec<(u32, usize)> = c.glob_no.iter().enumerate().map(|(g, &n)| (n, g)).collect();
    globals.sort();
    for (n, g) in globals {
        let d = &img.globals[g];
        out.put("globals", format!("g{n}:{}", c.s(d.name)), format!("flags={:#x} default={}", d.flags, c.konst(&d.default)));
    }

    for r in &img.resources {
        out.put("resources", format!("res({},{})", r.id, r.kind), c.so(r.path));
    }

    let mut insts: Vec<usize> = (0..img.instances.len()).collect();
    insts.sort_by_key(|&i| c.inst_no[i]);
    for i in insts {
        let d = &img.instances[i];
        out.put("instances", c.inst(InstId(i as u32)), format!("kind={} type={} init={}", d.kind, c.ty(d.ty), c.proco(d.init)));
    }

    let w = &img.world;
    let mut f = |field: &str, v: String| out.put("world", field.to_string(), v);
    f("default_mob", c.tyo(w.default_mob));
    f("default_turf", c.tyo(w.default_turf));
    f("default_area", c.tyo(w.default_area));
    f("global_procs", join(w.global_procs.iter(), |p| c.proc(*p).to_string(), ","));
    f("global_init", c.proco(w.global_init));
    f("domain", c.so(w.domain));
    f("name", c.so(w.name));
    f("tick_lag_ms", w.tick_lag_ms.to_string());
    f("client_type", c.tyo(w.client_type));
    f("image_type", c.tyo(w.image_type));
    f("savefile_byond_version", w.savefile_byond_version.to_string());
    f("eye/direction/control/import", format!("{}/{}/{}/{}", w.eye, w.direction, w.control, w.import_handler));
    f("client_script", c.so(w.client_script));
    f("client_script_files", join(w.client_script_files.iter(), |r| c.res(*r), ","));
    f("view_dimensions", w.view_dimensions.to_string());
    f("hub", format!("{}/{}/{}/{}", c.so(w.hub_password), c.so(w.server_name), w.hub_number, c.so(w.hub)));
    f("version", w.version.to_string());
    f("cache_lifespan", w.cache_lifespan.to_string());
    f("command", format!("{}/{}", c.so(w.command_text), c.so(w.command_prompt)));
    f("channel", c.so(w.channel));
    f("skin", c.reso(w.skin));
    f("icon_dimensions_format", format!("{:?}", w.icon_dimensions_format));

    let m = &img.map;
    out.put("map", "dimensions".into(), format!("{:?}", m.dimensions));
    for (n, run) in m.runs.iter().enumerate() {
        let contents = run
            .contents
            .map_or("-".into(), |cid| join(m.contents[cid.index()].iter(), |i| c.inst(*i), ","));
        out.put(
            "map",
            format!("run[{n}]"),
            format!("turf={} area={} contents=[{contents}] copies={}", c.insto(run.turf), c.insto(run.area), run.copies),
        );
    }
    for (n, o) in m.objects.iter().enumerate() {
        out.put("map", format!("object[{n}]"), format!("delta={} instance={}", o.cell_delta, c.inst(o.instance)));
    }
    out
}

/// Compare two images; `limit` samples are kept per kind of difference in each category.
pub fn diff(a: &ProgramImage, b: &ProgramImage, limit: usize) -> DiffReport {
    let ca = build(a);
    let cb = build(b);
    let sa = sections(&ca);
    let sb = sections(&cb);
    let mut names: Vec<&'static str> = sa.names.clone();
    for n in &sb.names {
        if !names.contains(n) {
            names.push(n);
        }
    }
    let empty = Entries::new();
    let mut report = DiffReport::default();
    for name in names {
        let ea = sa.map.get(name).unwrap_or(&empty);
        let eb = sb.map.get(name).unwrap_or(&empty);
        let mut cat = Category { name: name.to_string(), in_a: ea.len(), in_b: eb.len(), ..Default::default() };
        let (mut sample_a, mut sample_b, mut sample_d) = (0usize, 0usize, 0usize);
        for (k, va) in ea {
            match eb.get(k) {
                None => {
                    cat.only_a += 1;
                    if sample_a < limit {
                        sample_a += 1;
                        cat.samples.push(format!("only in A: {k} = {}", clip(va)));
                    }
                }
                Some(vb) if vb != va => {
                    cat.different += 1;
                    if sample_d < limit {
                        sample_d += 1;
                        let mut line = format!("differs: {k}\n    A: {}\n    B: {}", clip(va), clip(vb));
                        if name == "proc_code" {
                            line.push_str(&first_code_difference(&ca, &cb, k));
                        }
                        cat.samples.push(line);
                    }
                }
                _ => {}
            }
        }
        for (k, vb) in eb {
            if !ea.contains_key(k) {
                cat.only_b += 1;
                if sample_b < limit {
                    sample_b += 1;
                    cat.samples.push(format!("only in B: {k} = {}", clip(vb)));
                }
            }
        }
        report.categories.push(cat);
    }
    report
}

fn clip(s: &str) -> String {
    const MAX: usize = 300;
    if s.len() <= MAX {
        s.to_string()
    } else {
        let mut end = MAX;
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}... ({} bytes)", &s[..end], s.len())
    }
}

fn first_code_difference(a: &Canon, b: &Canon, key: &str) -> String {
    let find = |c: &Canon| c.proc_key.iter().position(|k| k == key);
    let (Some(pa), Some(pb)) = (find(a), find(b)) else { return String::new() };
    let la = a.proc_code_lines(&a.img.procs[pa]);
    let lb = b.proc_code_lines(&b.img.procs[pb]);
    for i in 0..la.len().max(lb.len()) {
        if la.get(i) != lb.get(i) {
            return format!(
                "\n    first difference at instruction {i}\n      A: {}\n      B: {}",
                la.get(i).map_or("(end)", |s| s.as_str()),
                lb.get(i).map_or("(end)", |s| s.as_str())
            );
        }
    }
    String::new()
}

impl std::fmt::Display for DiffReport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for c in &self.categories {
            writeln!(
                f,
                "{:<12} A={} B={} only-in-A={} only-in-B={} differing={}",
                c.name, c.in_a, c.in_b, c.only_a, c.only_b, c.different
            )?;
            for s in &c.samples {
                writeln!(f, "  {s}")?;
            }
        }
        writeln!(f, "total differences: {}", self.total())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::StringInterner;

    fn sample(reverse_tables: bool) -> ProgramImage {
        let mut strings = StringInterner::new();
        let (obj, mob, x, y) = if reverse_tables {
            let y = strings.intern(b"y");
            let x = strings.intern(b"x");
            let mob = strings.intern(b"/mob");
            (strings.intern(b"/obj"), mob, x, y)
        } else {
            (strings.intern(b"/obj"), strings.intern(b"/mob"), strings.intern(b"x"), strings.intern(b"y"))
        };
        let mut image = ProgramImage::new();
        let (gx, gy) = if reverse_tables { (GlobalId(1), GlobalId(0)) } else { (GlobalId(0), GlobalId(1)) };
        let mut globals = vec![
            GlobalDef { name: x, flags: 1, default: Const::Null },
            GlobalDef { name: y, flags: 1, default: Const::Number(1) },
        ];
        if reverse_tables {
            globals.reverse();
        }
        image.globals = globals;
        let mut types = vec![TypeDef { path: obj, ..TypeDef::default() }, TypeDef { path: mob, ..TypeDef::default() }];
        types[0].procs = vec![ProcId(0)];
        let code = vec![
            Insn { opcode: 0x3b, operands: vec![Operand::Var(VarRef::Global(gx)), Operand::Var(VarRef::Global(gy))] },
            Insn { opcode: 0x12, operands: vec![] },
        ];
        let proc = ProcDef {
            owner: ProcOwner::Type(TypeId(0)),
            is_verb: false,
            path: None,
            name: Some(x),
            desc: None,
            category: None,
            src_kind: 0,
            src_param: 255,
            flags_compact: 0,
            flags_extended: None,
            params: vec![],
            locals: vec![],
            source: None,
            code,
        };
        image.procs = vec![proc];
        image.types = types;
        image.strings = strings.finish();
        image
    }

    #[test]
    fn ids_and_string_order_do_not_matter() {
        let report = diff(&sample(false), &sample(true), 5);
        assert_eq!(report.total(), 0, "{report}");
    }

    #[test]
    fn a_changed_operand_is_found() {
        let a = sample(false);
        let mut b = sample(true);
        b.procs[0].code[0].operands.swap(0, 1);
        let report = diff(&a, &b, 5);
        assert!(report.total() > 0);
        let code = report.categories.iter().find(|c| c.name == "proc_code").unwrap();
        assert_eq!(code.different, 1);
        assert!(code.samples[0].contains("first difference at instruction 0"), "{report}");
    }

    #[test]
    fn a_changed_default_is_found() {
        let a = sample(false);
        let mut b = sample(false);
        b.globals[1].default = Const::Number(2);
        assert_eq!(diff(&a, &b, 5).categories.iter().find(|c| c.name == "globals").unwrap().different, 1);
    }
}
