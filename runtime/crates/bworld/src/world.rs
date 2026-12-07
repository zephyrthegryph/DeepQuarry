//! The object store, built from a `ProgramImage`.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use rustydream_bvm::{ListId, ListStore, ObjId, Text, Value};
use rustydream_image::{Const, GlobalId, Operand, ProcId, ProgramImage, StrId, TypeId, VarRef};

use crate::names::Names;
use crate::types::{TypeTable, proc_label};

#[derive(Clone, Debug)]
pub enum Kind {
    /// An object of an image type.
    Real,
    /// The `world` object.
    World,
    /// `world.log`.
    Log,
    /// `file("path")`.
    File(Vec<u8>),
    /// A savefile (index into `World::savefiles`).
    Savefile(usize),
    /// `savefile[key]`.
    SavefileNode(usize, Vec<u8>),
    /// An icon value (index into `World::icons`).
    Icon(usize),
    /// `filter(...)`: its named parameters.
    Filter(Vec<(Vec<u8>, Value)>),
}

#[derive(Clone, Debug)]
pub struct Obj {
    pub kind: Kind,
    pub ty: Option<TypeId>,
    /// Parallel to `types.info(ty).vars`.
    pub vars: Vec<Value>,
    /// Variables with no slot in the type's table (builtins the image does not declare).
    pub extra: Vec<(StrId, Value)>,
    pub loc: Option<ObjId>,
    pub contents: Vec<ObjId>,
    /// The list handed out for `contents`, refreshed on each read.
    pub contents_list: Option<ListId>,
    /// The live `vars` list handed out for this object.
    pub vars_list: Option<ListId>,
    /// `(x, y, z)` of a turf, 1-based; zero for everything else.
    pub pos: [u16; 3],
    pub deleted: bool,
}

/// What the world is told to do that it cannot do yet. Counted by name; the
/// boot report prints them sorted by count.
pub type Gaps = BTreeMap<String, u64>;

pub struct World {
    pub image: Arc<ProgramImage>,
    pub names: Names,
    pub types: TypeTable,
    pub objects: Vec<Obj>,
    pub lists: ListStore,
    /// `[x + y*dx + z*dx*dy]` turf of each map cell.
    pub cells: Vec<Option<ObjId>>,
    pub dims: [u16; 3],
    pub gaps: Gaps,
    /// `world.params` as pairs.
    pub params: Vec<(String, String)>,
    /// `world.time` in deciseconds (set by the scheduler).
    pub time: f32,
    /// Real time the current tick began (the scheduler resets it when the clock moves): `world.tick_usage` is the real time
    /// spent since, over `tick_lag`. The clock model: world time jumps to the next wake-up; the wall clock (`realtime`,
    /// `timeofday`) and the tick meter (`tick_usage`, `cpu`) stay real.
    pub tick_started: std::time::Instant,
    /// Bumped whenever an object is made or borrowed mutably (`obj_mut`): with the list store's generation, the heap generation.
    pub(crate) obj_gen: u64,
    /// `world.cpu`: the share of its tick the last finished tick used, in percent.
    pub last_tick_usage: f32,
    /// Lines written to `world.log`.
    pub log_lines: u64,
    pub echo_log: bool,
    /// When set, every `world.log` line (and every line the default `world/Error` prints) is also kept here: the host
    /// conformance runner reads the transcript from it.
    pub log_capture: Option<Vec<String>>,
    pub(crate) world_vars: HashMap<StrId, Value>,
    pub(crate) texts: Vec<Option<Text>>,
    pub(crate) defaults: Vec<Option<Arc<[Value]>>>,
    pub(crate) tags: HashMap<Vec<u8>, ObjId>,
    pub(crate) roots: Roots,
    /// `load_ext` handles: `(library, function)`; the handle value is the index plus one.
    pub(crate) ext_handles: Vec<(String, String)>,
    /// `BWORLD_HEAT_TRACE=x,y,z`: after every verdigris call, the solid temperature of that turf is read and every change
    /// is printed (`[heat-trace]`: world time, the bind, its DM caller, old -> new); the last value read.
    pub(crate) heat_trace: Option<[i32; 3]>,
    pub(crate) heat_trace_last: Option<f32>,
    /// The neighbourhood report of the traced turf was printed (once per run).
    pub(crate) heat_trace_reported: bool,
    /// Strings handed to verdigris binds, by id (they outlive one call).
    pub(crate) vg_strings: Vec<Text>,
    pub(crate) vg_string_ids: HashMap<Text, u32>,
    pub(crate) files: HashMap<Vec<u8>, ObjId>,
    pub(crate) typesof_cache: HashMap<Vec<TypeId>, Vec<Value>>,
    /// Each type's direct subtypes (built on the first `typesof`).
    pub(crate) type_children: Vec<Vec<TypeId>>,
    /// Objects made by the host (`grow_z`) that the interpreter has yet to construct ([`rustydream_bvm::Host::take_host_created`]).
    pub(crate) host_created: Vec<ObjId>,
    /// Turfs replaced in place by `new /turf/x(T)` (reported with the boot census).
    pub turfs_replaced: u64,
    /// `text2file()` append handles by path, kept open across calls.
    pub(crate) append_files: HashMap<String, std::fs::File>,
    pub(crate) savefiles: Vec<crate::files::Savefile>,
    pub(crate) icons: Vec<crate::files::IconData>,
    /// The full-sheet icon of each compiled resource read so far (`icon('x.dmi', ...)` filters a copy).
    pub(crate) icon_cache: std::collections::HashMap<u32, crate::files::IconData>,
    /// Decoded sheets by the address of their PNG bytes (shared by every icon made from one resource).
    pub(crate) icon_sheets: std::collections::HashMap<usize, Arc<rustydream_resources::icon::IconImage>>,
    /// The program's `.rsc`, where resource bytes live; set by the boot from the input path.
    pub rsc_path: Option<std::path::PathBuf>,
    /// Sight: the per-cell opacity/luminosity cache and the kernel's reusable grids (`sight.rs`).
    pub sight: crate::sight::SightCache,
    pub(crate) rsc: Option<crate::files::RscIndex>,
    /// Files `fcopy_rsc()` added to the resource cache at run time: (the path it was given, its bytes when added). Their
    /// `ResId`s follow the image's resources (`image.resources.len() + i`).
    pub(crate) dyn_res: Vec<(Vec<u8>, Arc<Vec<u8>>)>,
    /// `dyn_res` by a hash of (name, bytes): the entries that may equal a new one.
    pub(crate) dyn_res_index: std::collections::HashMap<u64, Vec<usize>>,
    /// Appearance snapshots by their look (`x.appearance` of equal looks is one value: host corpus `appearance_interned`).
    pub(crate) appearances: std::collections::HashMap<String, ObjId>,
    /// `BVM_PROFILE` is set: system init lines are recorded in `profile_marks` for the runner's per-system profile windows.
    pub profile_windows: bool,
    pub profile_marks: Vec<String>,
}

/// Types that classify objects (`ismob`, `isturf`, ...).
#[derive(Clone, Copy, Debug, Default)]
pub struct Roots {
    pub atom: Option<TypeId>,
    pub movable: Option<TypeId>,
    pub obj: Option<TypeId>,
    pub mob: Option<TypeId>,
    pub turf: Option<TypeId>,
    pub area: Option<TypeId>,
}

pub const WORLD_OBJ: ObjId = ObjId(0);
pub const LOG_OBJ: ObjId = ObjId(1);

impl World {
    /// Stages 1 and 2: the type tree and the empty object store.
    pub fn from_image(image: Arc<ProgramImage>) -> Self {
        let names = Names::new(image.clone());
        let types = TypeTable::build(&image, &names);
        let by = |p: &str| types.by_path(p);
        let roots = Roots {
            atom: by("/atom"),
            movable: by("/atom/movable"),
            obj: by("/obj"),
            mob: by("/mob"),
            turf: by("/turf"),
            area: by("/area"),
        };
        let nstr = image.strings.len();
        let ntypes = image.types.len();
        let pseudo = |kind| Obj {
            kind,
            ty: None,
            vars: Vec::new(),
            extra: Vec::new(),
            loc: None,
            contents: Vec::new(),
            contents_list: None,
            vars_list: None,
            pos: [0; 3],
            deleted: false,
        };
        let dims = image.map.dimensions;
        Self {
            names,
            types,
            objects: vec![pseudo(Kind::World), pseudo(Kind::Log)],
            lists: ListStore::new(),
            cells: Vec::new(),
            dims,
            gaps: Gaps::new(),
            params: Vec::new(),
            time: 0.0,
            tick_started: std::time::Instant::now(),
            last_tick_usage: 0.0,
            obj_gen: 0,
            log_lines: 0,
            echo_log: true,
            log_capture: None,
            world_vars: HashMap::new(),
            texts: vec![None; nstr],
            defaults: vec![None; ntypes],
            tags: HashMap::new(),
            roots,
            ext_handles: Vec::new(),
            heat_trace: std::env::var("BWORLD_HEAT_TRACE").ok().and_then(|s| {
                let v: Vec<i32> = s.split(',').filter_map(|p| p.trim().parse().ok()).collect();
                (v.len() == 3).then(|| [v[0], v[1], v[2]])
            }),
            heat_trace_last: None,
            heat_trace_reported: false,
            vg_strings: Vec::new(),
            vg_string_ids: HashMap::new(),
            files: HashMap::new(),
            typesof_cache: HashMap::new(),
            type_children: Vec::new(),
            append_files: HashMap::new(),
            host_created: Vec::new(),
            turfs_replaced: 0,
            savefiles: Vec::new(),
            icons: Vec::new(),
            icon_cache: Default::default(),
            icon_sheets: Default::default(),
            rsc_path: None,
            dyn_res: Vec::new(),
            dyn_res_index: std::collections::HashMap::new(),
            appearances: std::collections::HashMap::new(),
            profile_windows: std::env::var_os("BVM_PROFILE").is_some(),
            profile_marks: Vec::new(),
            sight: Default::default(),
            rsc: None,
            image,
        }
    }

    /// Count a named thing the world could not do.
    pub fn gap(&mut self, what: impl Into<String>) {
        *self.gaps.entry(what.into()).or_insert(0) += 1;
    }

    pub fn text_value(&mut self, id: StrId) -> Value {
        let n = self.image.strings.len();
        if id.index() >= n {
            return Value::Str(Arc::from(self.names.bytes(id)));
        }
        if let Some(t) = &self.texts[id.index()] {
            return Value::Str(t.clone());
        }
        let t: Text = Arc::from(self.image.strings[id.index()].as_slice());
        self.texts[id.index()] = Some(t.clone());
        Value::Str(t)
    }

    pub fn const_value(&mut self, c: &Const) -> Value {
        match *c {
            Const::Null | Const::Hidden(_) => Value::Null,
            Const::Number(bits) => Value::Num(f32::from_bits(bits)),
            Const::Str(s) => self.text_value(s),
            Const::Resource(r) => Value::Res(r),
            Const::Type { tag, ty } => Value::Type { tag, ty },
            Const::Primitive(t) => Value::Prim(t),
            Const::Proc(p) => Value::Proc(p),
            Const::Instance(i) => Value::Inst(i.0),
            Const::GlobalVars(_) => Value::GlobalVars,
        }
    }

    /// The `.dmb` root-category tag of a type (`Value::Type::tag`).
    pub fn type_tag(&self, ty: TypeId) -> u8 {
        let is = |r: Option<TypeId>| r.is_some_and(|r| self.types.is_a(ty, r));
        if is(self.roots.mob) {
            8
        } else if is(self.roots.movable) {
            9
        } else if is(self.roots.area) {
            11
        } else if is(self.roots.atom) {
            10
        } else {
            32
        }
    }

    pub fn type_value(&self, ty: TypeId) -> Value {
        Value::Type { tag: self.type_tag(ty), ty }
    }

    fn defaults_of(&mut self, ty: TypeId) -> Arc<[Value]> {
        if let Some(d) = &self.defaults[ty.index()] {
            return d.clone();
        }
        let n = self.types.info(ty).vars.len();
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let c = self.types.info(ty).vars[i].1;
            out.push(self.const_value(&c));
        }
        let d: Arc<[Value]> = out.into();
        self.defaults[ty.index()] = Some(d.clone());
        d
    }

    /// A new object of `ty` with the type's constant defaults. A default built
    /// by code (`Hidden`) is null until the type's initializer procs run.
    pub fn create_object(&mut self, ty: TypeId) -> ObjId {
        let vars = self.defaults_of(ty).to_vec();
        self.obj_gen += 1;
        self.objects.push(Obj {
            kind: Kind::Real,
            ty: Some(ty),
            vars,
            extra: Vec::new(),
            loc: None,
            contents: Vec::new(),
            contents_list: None,
            vars_list: None,
            pos: [0; 3],
            deleted: false,
        });
        ObjId((self.objects.len() - 1) as u32)
    }

    pub fn var_slot(&self, ty: TypeId, name: StrId) -> Option<usize> {
        self.types.info(ty).vars.binary_search_by_key(&name, |e| e.0).ok()
    }

    pub fn obj(&self, o: ObjId) -> &Obj {
        &self.objects[o.0 as usize]
    }

    pub fn obj_mut(&mut self, o: ObjId) -> &mut Obj {
        self.obj_gen += 1;
        &mut self.objects[o.0 as usize]
    }

    /// Move `o` into `to` (or out of the world). Updates both contents lists.
    pub fn relocate(&mut self, o: ObjId, to: Option<ObjId>) {
        let sight = self.sight_relevant(o);
        let from = self.obj(o).loc;
        if let Some(old) = from {
            let c = &mut self.obj_mut(old).contents;
            if let Some(at) = c.iter().position(|x| *x == o) {
                c.remove(at);
            }
        }
        self.obj_mut(o).loc = to;
        if let Some(new) = to {
            // A turf holds its objs before its mobs, each in arrival order (sight corpus `contents_order_turf`).
            let before_mobs = self.obj(new).pos[2] != 0 && !self.is_type(o, self.roots.mob);
            let at = if before_mobs {
                let mob = self.roots.mob;
                self.obj(new).contents.iter().position(|x| self.is_type(*x, mob))
            } else {
                None
            };
            let c = &mut self.obj_mut(new).contents;
            match at {
                Some(i) => c.insert(i, o),
                None => c.push(o),
            }
        }
        if sight {
            for t in [from, to].into_iter().flatten() {
                if self.obj(t).pos[2] != 0 {
                    self.sight_touch_turf(t);
                }
            }
        }
    }

    /// `(x, y, z)` of the turf an object is on (itself, or the first turf up its `loc` chain).
    pub fn coords(&self, o: ObjId) -> Option<[u16; 3]> {
        let mut cur = Some(o);
        for _ in 0..16 {
            let obj = self.obj(cur?);
            if obj.pos[2] != 0 {
                return Some(obj.pos);
            }
            cur = obj.loc;
        }
        None
    }

    pub fn turf_at(&self, x: i32, y: i32, z: i32) -> Option<ObjId> {
        let [dx, dy, dz] = self.dims;
        if x < 1 || y < 1 || z < 1 || x > i32::from(dx) || y > i32::from(dy) || z > i32::from(dz) {
            return None;
        }
        let at = (x - 1) as usize + (y - 1) as usize * usize::from(dx) + (z - 1) as usize * usize::from(dx) * usize::from(dy);
        self.cells.get(at).copied().flatten()
    }

    pub fn is_type(&self, o: ObjId, root: Option<TypeId>) -> bool {
        match (self.obj(o).ty, root) {
            (Some(t), Some(r)) => self.types.is_a(t, r),
            _ => false,
        }
    }

    /// Type chain leaf first, root last.
    pub fn chain(&self, ty: TypeId) -> Vec<TypeId> {
        let mut out = vec![ty];
        let mut cur = ty;
        while let Some(p) = self.types.info(cur).parent {
            out.push(p);
            cur = p;
        }
        out
    }

    /// The globals the global initializer assigns, in the order it first
    /// assigns them, with the source line when the program has debug markers.
    /// This is the run order the interpreter reproduces.
    pub fn global_init_order(&self) -> Vec<(GlobalId, Option<(StrId, u32)>)> {
        let Some(init) = self.image.world.global_init else { return Vec::new() };
        let proc = &self.image.procs[init.index()];
        let mut seen = vec![false; self.image.globals.len()];
        let mut out = Vec::new();
        let mut at: Option<(StrId, u32)> = None;
        let mut file: Option<StrId> = None;
        for insn in &proc.code {
            match (insn.opcode, insn.operands.first()) {
                (0x84, Some(Operand::Str(s))) => file = Some(*s),
                (0x85, Some(Operand::Word(l))) => at = file.map(|f| (f, *l)),
                (0x34 | 0x35, Some(Operand::Var(VarRef::Global(g)))) => {
                    if !std::mem::replace(&mut seen[g.index()], true) {
                        out.push((*g, at));
                    }
                }
                _ => {}
            }
        }
        out
    }

    pub fn proc_label(&self, p: ProcId) -> String {
        proc_label(&self.image, p)
    }
}

impl World {
    /// `world.tick_usage`: percent of `tick_lag` of real time spent since the current tick began.
    pub fn tick_usage(&self) -> f32 {
        let lag_ms = if self.image.world.tick_lag_ms == 0 { 100.0 } else { self.image.world.tick_lag_ms as f64 };
        (self.tick_started.elapsed().as_secs_f64() * 1000.0 / lag_ms * 100.0) as f32
    }

    /// The scheduler moved the clock to a new tick: the tick meter starts again.
    pub fn begin_tick(&mut self) {
        self.last_tick_usage = self.tick_usage();
        self.tick_started = std::time::Instant::now();
    }
}

impl World {
    /// Grow the map to `new_dz` levels: every new cell gets a turf of `world.turf` in the `world.area` area (the one
    /// instance of that type, made if the map has none), queued for construction by the interpreter.
    /// `new /turf/x(T)` with `T` on the map: BYOND replaces the turf at that cell in place. The reference stays the same
    /// (a turf reference is its cell), now of the new type with that type's defaults; what it holds and its area stay.
    /// Returns the turf to construct, or `None` when `at` is not on the map (a fresh object is made then).
    pub fn replace_turf(&mut self, ty: TypeId, at: ObjId) -> Option<ObjId> {
        if !self.roots.turf.is_some_and(|r| self.types.is_a(ty, r)) {
            return None;
        }
        let o = self.objects.get(at.0 as usize)?;
        if o.deleted || !matches!(o.kind, Kind::Real) {
            return None;
        }
        let [x, y, z] = self.coords(at)?;
        let t = self.turf_at(i32::from(x), i32::from(y), i32::from(z))?;
        let vars = self.defaults_of(ty).to_vec();
        let turf = self.obj_mut(t);
        turf.ty = Some(ty);
        turf.vars = vars;
        turf.extra.clear();
        turf.vars_list = None;
        self.turfs_replaced += 1;
        self.sight_touch_turf(t);
        Some(t)
    }

    /// `world.maxx`/`maxy` raised: the grid is laid out again at the new width and height (each turf keeps its object and its
    /// place) and the new cells get `world.turf` in `world.area`, as `grow_z` does for a new level. Lowering is not done.
    pub fn grow_xy(&mut self, new_dx: u16, new_dy: u16) {
        let [dx, dy, dz] = self.dims;
        let (nx, ny) = (new_dx.max(dx), new_dy.max(dy));
        if (nx, ny) == (dx, dy) {
            return;
        }
        let old = std::mem::take(&mut self.cells);
        let nlayer = usize::from(nx) * usize::from(ny);
        self.cells = vec![None; nlayer * usize::from(dz)];
        for z in 0..usize::from(dz) {
            for y in 0..usize::from(dy) {
                for x in 0..usize::from(dx) {
                    let from = x + y * usize::from(dx) + z * usize::from(dx) * usize::from(dy);
                    self.cells[x + y * usize::from(nx) + z * nlayer] = old.get(from).copied().flatten();
                }
            }
        }
        self.dims = [nx, ny, dz];
        self.sight_invalidate();
        let turf_ty = self.image.world.default_turf;
        let area_ty = self.image.world.default_area;
        let area = area_ty.map(|at| {
            match self.objects.iter().position(|o| !o.deleted && matches!(o.kind, Kind::Real) && o.ty == Some(at)) {
                Some(i) => ObjId(i as u32),
                None => {
                    let a = self.create_object(at);
                    self.host_created.push(a);
                    a
                }
            }
        });
        let mut made = 0usize;
        if let Some(tt) = turf_ty {
            for z in 0..dz {
                for y in 0..ny {
                    for x in 0..nx {
                        if x < dx && y < dy {
                            continue;
                        }
                        let t = self.create_object(tt);
                        self.obj_mut(t).pos = [x + 1, y + 1, z + 1];
                        if let Some(a) = area {
                            self.obj_mut(t).loc = Some(a);
                            self.obj_mut(a).contents.push(t);
                        }
                        self.cells[usize::from(x) + usize::from(y) * usize::from(nx) + usize::from(z) * nlayer] = Some(t);
                        self.host_created.push(t);
                        made += 1;
                    }
                }
            }
        } else {
            self.gap("world.maxx/maxy grown with no world.turf: the new cells are empty");
        }
        eprintln!("[bworld] world size {dx}x{dy} -> {nx}x{ny}: {made} turfs made");
    }

    pub fn grow_z(&mut self, new_dz: u16) {
        let [dx, dy, dz] = self.dims;
        if new_dz <= dz {
            return;
        }
        let layer = usize::from(dx) * usize::from(dy);
        let turf_ty = self.image.world.default_turf;
        let area_ty = self.image.world.default_area;
        let area = area_ty.map(|at| {
            match self.objects.iter().position(|o| !o.deleted && matches!(o.kind, Kind::Real) && o.ty == Some(at)) {
                Some(i) => ObjId(i as u32),
                None => {
                    let a = self.create_object(at);
                    self.host_created.push(a);
                    a
                }
            }
        });
        self.cells.resize(layer * usize::from(new_dz), None);
        self.sight_invalidate();
        let mut made = 0usize;
        for z in dz..new_dz {
            for y in 0..dy {
                for x in 0..dx {
                    let Some(tt) = turf_ty else { continue };
                    let t = self.create_object(tt);
                    self.obj_mut(t).pos = [x + 1, y + 1, z + 1];
                    if let Some(a) = area {
                        self.obj_mut(t).loc = Some(a);
                        self.obj_mut(a).contents.push(t);
                    }
                    let at = usize::from(x) + usize::from(y) * usize::from(dx) + usize::from(z) * layer;
                    self.cells[at] = Some(t);
                    self.host_created.push(t);
                    made += 1;
                }
            }
        }
        self.dims[2] = new_dz;
        eprintln!("[bworld] world.maxz {dz} -> {new_dz}: {made} turfs made ({:?} in {:?})", turf_ty.map(|t| self.image.text(self.image.types[t.index()].path)), area_ty.map(|t| self.image.text(self.image.types[t.index()].path)));
        if turf_ty.is_none() {
            self.gap("world.maxz grown with no world.turf: the new cells are empty");
        }
    }
}
