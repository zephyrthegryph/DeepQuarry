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

/// Same stored value (identity for handles, bits for numbers, bytes for text): what a copy of a default still holds.
fn same_value(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Num(x), Value::Num(y)) => x.to_bits() == y.to_bits(),
        (Value::Str(x), Value::Str(y)) => x == y,
        (Value::Null, Value::Null) => true,
        _ => a.dm_eq(b) && std::mem::discriminant(a) == std::mem::discriminant(b),
    }
}

/// Writes kept as overrides on the shared default vector before the object takes a vector of its own.
pub const SPARSE_MAX: usize = 16;

impl Obj {
    /// The value of slot `slot`: an override, else the base vector.
    #[inline]
    pub fn slot(&self, slot: usize) -> Option<&Value> {
        for (s, v) in &self.own {
            if *s as usize == slot {
                return Some(v);
            }
        }
        self.base.get(slot)
    }

    /// Calls `f` with every stored value (the base with its overrides applied; order: the base's slots not overridden,
    /// then the overrides). One pass: the overridden slots are a bit mask, not a search per slot.
    pub fn for_each_slot_value(&self, mut f: impl FnMut(&Value)) {
        if self.own.is_empty() {
            self.base.iter().for_each(f);
            return;
        }
        let mut mask = [0u64; 8];
        let mut wide = false;
        for (s, _) in &self.own {
            match mask.get_mut(*s as usize / 64) {
                Some(m) => *m |= 1 << (*s % 64),
                None => wide = true,
            }
        }
        for (i, v) in self.base.iter().enumerate() {
            let hidden = match mask.get(i / 64) {
                Some(m) => m & (1 << (i % 64)) != 0,
                None => wide && self.own.iter().any(|e| e.0 as usize == i),
            };
            if !hidden {
                f(v);
            }
        }
        for (_, v) in &self.own {
            f(v);
        }
    }

    pub fn slot_count(&self) -> usize {
        self.base.len()
    }
}

/// Counts of object variable storage (`World::set_slot`).
#[derive(Clone, Debug, Default)]
pub struct SlotStats {
    /// Objects whose first write copied the type's default vector, and the bytes those copies took.
    pub copies: u64,
    pub copied_bytes: u64,
    /// Slot writes to turfs, and turfs that took their own vector.
    pub turf_writes: u64,
    pub turf_copies: u64,
    /// `BVM_PROFILE=1`: slot writes to turfs by variable name.
    pub turf_write_names: HashMap<StrId, u64>,
}

#[derive(Clone, Debug)]
pub struct Obj {
    pub kind: Kind,
    pub ty: Option<TypeId>,
    /// Indexed by slot (`types.info(ty).slots`): the type's shared default vector (`World::defaults_of`) while the object has
    /// written few variables, the object's own vector once it has written many ([`World::set_slot`]). BYOND keeps the type's
    /// defaults and what an instance changed; read a slot with [`Obj::slot`].
    pub base: Arc<[Value]>,
    /// What the object changed while `base` is shared: (slot, value), at most [`SPARSE_MAX`] entries; empty once `base` is its own.
    pub own: Vec<(u32, Value)>,
    /// Preorder number of the type (`TypeInfo::pre`) for a real object, `u32::MAX` otherwise: the field cache's guard.
    pub pre: u32,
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
    /// The record is free: the object was destroyed and its id waits in [`World::free_ids`] for the next object made.
    pub freed: bool,
    /// The tag registry holds the object (a non-null `tag` counts as a reference: host corpus `lt_refcount_places`).
    pub tagged: bool,
}

/// What the world is told to do that it cannot do yet. Counted by name; the
/// boot report prints them sorted by count.
pub type Gaps = BTreeMap<String, u64>;

/// What a `world.Profile()` call asks of the runtime's sampled profiler (bvm `stackprof.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileRequest {
    /// `PROFILE_START` / `PROFILE_REFRESH` (0): profile from here on.
    Start,
    /// `PROFILE_STOP` (1).
    Stop,
    /// `PROFILE_CLEAR` / `PROFILE_RESTART` (2): drop what was sampled so far.
    Clear,
    /// `PROFILE_REFRESH` with a `format`: write what was sampled since the last write as one window (`stackdump.rs`).
    Dump,
}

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
    /// By variable name: the preorder ranges of the types that first have it as a slot (`builtin_guard`).
    pub(crate) slot_owners: HashMap<StrId, Vec<(u32, u32)>>,
    /// Object slot writes and copy-on-write copies (`BVM_PROFILE` prints them with the boot report).
    pub slot_stats: SlotStats,
    pub(crate) texts: Vec<Option<Text>>,
    pub(crate) defaults: Vec<Option<Arc<[Value]>>>,
    pub(crate) tags: HashMap<Vec<u8>, ObjId>,
    pub(crate) roots: Roots,
    /// `load_ext` handles, the verdigris string table, the ext traces and counters (`ext.rs`).
    pub(crate) ext: crate::ext::ExtState,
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
    /// The object whose `contents` each handed-out contents list is: a list proc that edits one (`A.contents.Add(T)`) moves the objects.
    pub(crate) contents_owner: rustydream_bvm::fxhash::FxHashMap<rustydream_bvm::ListId, ObjId>,
    /// The `vis_contents` lists of atoms and images, with the atom or image each belongs to: each holds an object once (host corpus
    /// `vis_contents_unique`); `x.vis_locs` is the owners of the lists that hold `x` (host corpus `vis_locs_owners`).
    pub(crate) vis_lists: rustydream_bvm::fxhash::FxHashMap<rustydream_bvm::ListId, ObjId>,
    /// `walk()`, `walk_to()`, `walk_towards()`, `walk_away()`, `walk_rand()`: each mover's one walk, by object index (one walk
    /// per mover; a new walk replaces it, a walk to 0 or null stops it). The scheduler steps them (`run.rs`, `step_walks`).
    pub(crate) walks: std::collections::BTreeMap<u32, Walk>,
    /// Objects whose handed-out `contents` list still matches their contents (and, for an area, what stands on its turfs): a read gives the
    /// same list again instead of building it (the map reader reads its area's contents once per turf it places).
    /// The length each was handed out with: a list edited through an alias (`var/list/L = A.contents; L -= x`) is built again.
    pub(crate) contents_fresh: rustydream_bvm::fxhash::FxHashMap<ObjId, usize>,
    pub(crate) savefiles: Vec<crate::files::Savefile>,
    /// The sqlite state of `/database` and `/database/query` objects, by object index (`database.rs`).
    pub(crate) databases: rustydream_bvm::fxhash::FxHashMap<u32, crate::database::DbObj>,
    /// The listener `world.OpenPort` (or `BWORLD_PORT`) opened, and the queue its I/O threads fill (`net.rs`).
    pub net: Option<crate::net::Net>,
    /// The logged-in connections and their `/client` objects (`client.rs`).
    pub clients: crate::client::Clients,
    /// The map stream's world side (`mapnet.rs`), made at the first login; `map_live` while a client is logged in.
    pub map: Option<Box<crate::mapnet::MapNet>>,
    pub(crate) map_live: bool,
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
    /// The key of each snapshot in `appearances` (it leaves the table when freed).
    pub(crate) appearance_of: rustydream_bvm::fxhash::FxHashMap<ObjId, String>,
    /// The empty slot vector a freed object keeps: one shared allocation, not one per free.
    pub(crate) empty_base: Arc<[Value]>,
    /// Ids of destroyed objects, the last freed on top: the next object made takes it (DreamDaemon gives a destroyed object's
    /// id to the next one: host corpus `lt_ref_reuse`).
    pub(crate) free_ids: Vec<u32>,
    /// Types whose default vector holds an object or list (each new object counts those).
    pub(crate) defaults_hold: Vec<Option<bool>>,
    /// Per type: whether its default `tag` is set (`new_object` registers it), worked out at its first `new`.
    pub(crate) default_tag: Vec<Option<bool>>,
    /// `BVM_PROFILE` is set: system init lines are recorded in `profile_marks` for the runner's per-system profile windows.
    pub profile_windows: bool,
    pub profile_marks: Vec<String>,
    /// `world.Profile()` calls not yet acted on: the runner applies them after the slice (`run.rs` `profile_requests`), since
    /// the profiler is the interpreter's and a built-in has only the world.
    pub profile_requests: Vec<ProfileRequest>,
    /// `BWORLD_STATE_DIGEST=<dir>`: the state digest (`digest.rs`): creation indices, pending digests, the deterministic clock.
    pub digest: Option<Box<crate::digest::DigestPlan>>,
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
    /// `/image`, read on every object created and freed (appearance holders): looked up once, not by path each time.
    pub image: Option<TypeId>,
}

pub const WORLD_OBJ: ObjId = ObjId(0);
/// The field-cache type key of the `world` object (no type has it): its built-ins `time`, `maxx`, ... are cached by id.
pub const WORLD_KEY: u32 = u32::MAX - 1;
/// A field-cache slot at or above this is a built-in the host computes, by id ([`crate::host`] `slot_read`), not a stored slot.
pub const BUILTIN_SLOT: u32 = 0x8000_0000;
pub const BI_LOC: u32 = 1;
pub const BI_X: u32 = 2;
pub const BI_Y: u32 = 3;
pub const BI_Z: u32 = 4;
pub const BI_TYPE: u32 = 5;
pub const BI_WORLD_TIME: u32 = 6;
pub const BI_WORLD_MAXX: u32 = 7;
pub const BI_WORLD_MAXY: u32 = 8;
pub const BI_WORLD_MAXZ: u32 = 9;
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
            image: by("/image"),
        };
        let nstr = image.strings.len();
        let ntypes = image.types.len();
        let pseudo = |kind| Obj {
            kind,
            ty: None,
            base: Arc::from(Vec::new()),
            own: Vec::new(),
            pre: u32::MAX,
            extra: Vec::new(),
            loc: None,
            contents: Vec::new(),
            contents_list: None,
            vars_list: None,
            pos: [0; 3],
            deleted: false,
            freed: false,
            tagged: false,
        };
        let dims = image.map.dimensions;
        Self {
            names,
            types,
            objects: vec![Obj { pre: WORLD_KEY, ..pseudo(Kind::World) }, pseudo(Kind::Log)],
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
            slot_stats: SlotStats::default(),
            slot_owners: HashMap::new(),
            texts: vec![None; nstr],
            defaults: vec![None; ntypes],
            tags: HashMap::new(),
            roots,
            ext: crate::ext::ExtState::from_env(),
            files: HashMap::new(),
            typesof_cache: HashMap::new(),
            type_children: Vec::new(),
            append_files: HashMap::new(),
            contents_owner: Default::default(),
            vis_lists: Default::default(),
            walks: std::collections::BTreeMap::new(),
            contents_fresh: Default::default(),
            host_created: Vec::new(),
            turfs_replaced: 0,
            savefiles: Vec::new(),
            databases: Default::default(),
            net: None,
            clients: Default::default(),
            map: None,
            map_live: false,
            icons: Vec::new(),
            icon_cache: Default::default(),
            icon_sheets: Default::default(),
            rsc_path: None,
            dyn_res: Vec::new(),
            dyn_res_index: std::collections::HashMap::new(),
            appearances: std::collections::HashMap::new(),
            appearance_of: Default::default(),
            empty_base: Arc::from(Vec::new()),
            free_ids: Vec::new(),
            defaults_hold: Vec::new(),
            default_tag: Vec::new(),
            profile_windows: std::env::var_os("BVM_PROFILE").is_some(),
            profile_marks: Vec::new(),
            profile_requests: Vec::new(),
            digest: crate::digest::DigestPlan::from_env().map(Box::new),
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

    pub(crate) fn defaults_of(&mut self, ty: TypeId) -> Arc<[Value]> {
        if let Some(d) = &self.defaults[ty.index()] {
            return d.clone();
        }
        let n = self.types.info(ty).layout.len();
        let mut out = Vec::with_capacity(n);
        for s in 0..n {
            let at = self.types.info(ty).layout[s];
            let c = self.types.info(ty).vars.get(at as usize).map(|e| e.1);
            out.push(c.map_or(Value::Null, |c| self.const_value(&c)));
        }
        // A compiled `color = "#000"` reads back normalised on an instance (`#000000`), while `initial(color)` keeps the text
        // (host corpus `color_text_normalised`).
        let holder = self.roots.atom.is_some_and(|a| self.types.is_a(ty, a)) || self.roots.image.is_some_and(|i| self.types.is_a(ty, i));
        if let Some(slot) = self.var_slot(ty, self.names.builtin.color).filter(|_| holder) {
            if let Some(Value::Str(t)) = out.get(slot) {
                let (stored, _) = crate::icons::color_var_text(t);
                out[slot] = stored.unwrap_or(Value::Null);
            }
        }
        let d: Arc<[Value]> = out.into();
        self.defaults[ty.index()] = Some(d.clone());
        d
    }

    /// A new object of `ty` with the type's constant defaults. A default built
    /// by code (`Hidden`) is null until the type's initializer procs run. It takes the id of the object destroyed last, if any.
    pub fn create_object(&mut self, ty: TypeId) -> ObjId {
        let base = self.defaults_of(ty);
        self.obj_gen += 1;
        let rec = Obj {
            kind: Kind::Real,
            ty: Some(ty),
            base,
            own: Vec::new(),
            pre: self.types.info(ty).pre,
            extra: Vec::new(),
            loc: None,
            contents: Vec::new(),
            contents_list: None,
            vars_list: None,
            pos: [0; 3],
            deleted: false,
            freed: false,
            tagged: false,
        };
        let id = match self.free_ids.pop() {
            Some(i) => {
                self.objects[i as usize] = rec;
                ObjId(i)
            }
            None => {
                self.objects.push(rec);
                ObjId((self.objects.len() - 1) as u32)
            }
        };
        self.lists.rc.born(Value::Obj(id));
        if let Some(d) = self.digest.as_mut() {
            d.note_created(id);
        }
        if self.defaults_hold_handles(ty) {
            let base = self.objects[id.0 as usize].base.clone();
            for v in base.iter() {
                self.lists.rc.inc(v);
            }
        }
        id
    }

    /// Whether `ty`'s default vector holds an object or a list.
    fn defaults_hold_handles(&mut self, ty: TypeId) -> bool {
        let i = ty.index();
        if self.defaults_hold.len() <= i {
            self.defaults_hold.resize(i + 1, None);
        }
        if let Some(b) = self.defaults_hold[i] {
            return b;
        }
        let b = self.defaults_of(ty).iter().any(|v| matches!(v, Value::Obj(_) | Value::List(_)));
        self.defaults_hold[i] = Some(b);
        b
    }

    /// Every value `o`'s places hold stops being held: its slots, its extra variables, the tag registry's hold and the lists
    /// it caches. Used when the object is deleted or destroyed.
    pub(crate) fn release_places(&mut self, o: ObjId) {
        let empty = self.empty_base.clone();
        self.release_slots(o, empty);
        let obj = &mut self.objects[o.0 as usize];
        let tagged = std::mem::replace(&mut obj.tagged, false);
        let contents_list = obj.contents_list.take();
        obj.vars_list = None;
        if tagged {
            self.lists.rc.dec_obj(o);
            self.tags.retain(|_, t| *t != o);
        }
        if let Some(l) = contents_list {
            self.contents_owner.remove(&l);
            self.lists.rc.dec_list(l);
        }
        if !self.contents_fresh.is_empty() {
            self.contents_fresh.remove(&o);
        }
    }

    /// `o`'s slots and extra variables let go of their values; its slots become `base` (a turf replaced in place takes its new
    /// type's defaults, which it then holds).
    pub(crate) fn release_slots(&mut self, o: ObjId, base: Arc<[Value]>) {
        self.obj_gen += 1;
        // Most types' defaults hold no object or list: then only the overrides and extras can hold one.
        let base_handles = match self.objects[o.0 as usize].ty {
            Some(t) => self.defaults_hold_handles(t),
            None => true,
        };
        let obj = &mut self.objects[o.0 as usize];
        let base = std::mem::replace(&mut obj.base, base);
        let own = std::mem::take(&mut obj.own);
        let extra = std::mem::take(&mut obj.extra);
        if !base_handles {
            let rc = &mut self.lists.rc;
            for v in own.iter().map(|(_, v)| v).chain(extra.iter().map(|e| &e.1)) {
                rc.dec(v);
            }
            let now = self.objects[o.0 as usize].base.clone();
            if !now.is_empty() {
                for v in now.iter() {
                    self.lists.rc.inc(v);
                }
            }
            return;
        }
        // The base with its overrides applied, released last first (DreamDaemon frees what an object held after its Del()).
        let mut vals: Vec<Value> = base.iter().cloned().collect();
        for (s, v) in own {
            if let Some(x) = vals.get_mut(s as usize) {
                *x = v;
            }
        }
        let rc = &mut self.lists.rc;
        for v in vals.iter().chain(extra.iter().map(|e| &e.1)) {
            rc.dec(v);
        }
        let now = self.objects[o.0 as usize].base.clone();
        for v in now.iter() {
            self.lists.rc.inc(v);
        }
    }

    pub fn var_slot(&self, ty: TypeId, name: StrId) -> Option<usize> {
        self.types.slot_of(ty, name)
    }

    /// For a built-in variable `name` that type `t` does not store: the preorder range of the highest ancestor of `t` whose
    /// whole subtree stores no variable of that name (every object there reads the built-in).
    pub(crate) fn builtin_guard(&mut self, t: TypeId, name: StrId) -> (u32, u32) {
        if !self.slot_owners.contains_key(&name) {
            let mut owners = Vec::new();
            for (i, info) in self.types.types.iter().enumerate() {
                if self.types.slot_of(TypeId(i as u32), name).is_some() && info.parent.is_none_or(|p| self.types.slot_of(p, name).is_none()) {
                    owners.push((info.pre, info.last));
                }
            }
            self.slot_owners.insert(name, owners);
        }
        let owners = &self.slot_owners[&name];
        let free = |lo: u32, hi: u32| owners.iter().all(|&(a, b)| b < lo || a > hi);
        let mut best = (self.types.info(t).pre, self.types.info(t).pre);
        let mut cur = Some(t);
        while let Some(c) = cur {
            let i = self.types.info(c);
            if !free(i.pre, i.last) {
                break;
            }
            best = (i.pre, i.last);
            cur = i.parent;
        }
        best
    }

    /// One line on object storage: objects, turfs, how many still share their type's default vector, the bytes of the
    /// object records and of their own vectors, bytes per atom, slot writes and copy-on-write copies.
    pub fn storage_report(&self) -> String {
        let (mut real, mut turfs, mut shared, mut own_bytes, mut turf_own) = (0u64, 0u64, 0u64, 0u64, 0u64);
        let mut heap = 0u64;
        let mut turf_slots = 0u64;
        let mut turf_differ = 0u64;
        let mut sparse = 0u64;
        let mut overrides = 0u64;
        for o in &self.objects {
            if !matches!(o.kind, Kind::Real) || o.deleted {
                continue;
            }
            real += 1;
            let is_turf = o.pos[2] != 0;
            if is_turf {
                turfs += 1;
                turf_slots += o.base.len() as u64;
            }
            if Arc::strong_count(&o.base) > 1 {
                shared += 1;
                if !o.own.is_empty() {
                    sparse += 1;
                    overrides += o.own.len() as u64;
                }
                if is_turf {
                    turf_differ += o.own.len() as u64;
                }
            } else {
                own_bytes += (o.base.len() * std::mem::size_of::<Value>()) as u64;
                if is_turf {
                    turf_own += 1;
                    if let Some(Some(d)) = o.ty.map(|t| self.defaults.get(t.index()).cloned().flatten()) {
                        turf_differ += o.base.iter().zip(d.iter()).filter(|(a, b)| !same_value(a, b)).count() as u64;
                    }
                }
            }
            heap += (o.own.capacity() * std::mem::size_of::<(u32, Value)>() + o.extra.capacity() * std::mem::size_of::<(StrId, Value)>() + o.contents.capacity() * 4) as u64;
        }
        let rec = std::mem::size_of::<Obj>() as u64;
        let per = (real * rec + own_bytes + heap) as f64 / real.max(1) as f64;
        let s = &self.slot_stats;
        let mut names: Vec<(&StrId, &u64)> = s.turf_write_names.iter().collect();
        names.sort_by(|a, b| b.1.cmp(a.1));
        let names: Vec<String> = names.iter().take(16).map(|(k, n)| format!("{} {n}", String::from_utf8_lossy(self.image.string(**k)))).collect();
        format!(
            "{real} objects ({turfs} turfs, {:.0} slots each), {shared} sharing their type's defaults ({sparse} with {overrides} overrides); record {rec} B, own vectors {:.1} MB, overrides+extras+contents {:.1} MB: {per:.0} B per object; value {} B; slot writes to turfs {} ({:.2} per turf), turfs with their own vector {turf_own}, slots differing from the type's default {:.2} per turf; vectors copied {} ({:.1} MB); turf writes by name: {}",
            turf_slots as f64 / turfs.max(1) as f64,
            own_bytes as f64 / 1e6,
            heap as f64 / 1e6,
            std::mem::size_of::<Value>(),
            s.turf_writes,
            s.turf_writes as f64 / turfs.max(1) as f64,
            turf_differ as f64 / turfs.max(1) as f64,
            s.copies,
            s.copied_bytes as f64 / 1e6,
            names.join(", ")
        )
    }

    /// Write slot `slot` of `o`. While the object shares its type's default vector the write is an override (a value the
    /// same as the default removes it: reads cannot tell); past [`SPARSE_MAX`] overrides the object copies the vector and
    /// writes in place from then on. Counted for the profile.
    pub fn set_slot(&mut self, o: ObjId, slot: usize, v: Value) {
        self.obj_gen += 1;
        if self.map_live {
            self.map_note_slot(o, slot);
        }
        // The slot holds `v` from now on and lets go of its old value.
        if matches!(v, Value::Obj(_) | Value::List(_)) {
            self.lists.rc.inc(&v);
        }
        if let Some(old @ (Value::Obj(_) | Value::List(_))) = self.objects[o.0 as usize].slot(slot) {
            let old = old.clone();
            self.lists.rc.dec(&old);
        }
        let obj = &mut self.objects[o.0 as usize];
        let turf = obj.pos[2] != 0;
        if turf {
            self.slot_stats.turf_writes += 1;
            if self.profile_windows {
                if let Some(t) = obj.ty {
                    let info = self.types.info(t);
                    if let Some(e) = info.layout.get(slot).and_then(|&i| info.vars.get(i as usize)) {
                        *self.slot_stats.turf_write_names.entry(e.0).or_insert(0) += 1;
                    }
                }
            }
        }
        // The object's own vector (the type's default vector is always shared: the defaults cache holds it).
        if Arc::strong_count(&obj.base) == 1 {
            if let Some(x) = Arc::get_mut(&mut obj.base).and_then(|b| b.get_mut(slot)) {
                *x = v;
            }
            return;
        }
        let at = obj.own.iter().position(|e| e.0 as usize == slot);
        if obj.base.get(slot).is_some_and(|d| same_value(d, &v)) {
            if let Some(at) = at {
                obj.own.swap_remove(at);
            }
            return;
        }
        match at {
            Some(at) => obj.own[at].1 = v,
            None if obj.own.len() < SPARSE_MAX => obj.own.push((slot as u32, v)),
            None => {
                let mut mine: Vec<Value> = obj.base.to_vec();
                for (s, x) in obj.own.drain(..) {
                    mine[s as usize] = x;
                }
                mine[slot] = v;
                self.slot_stats.copies += 1;
                self.slot_stats.copied_bytes += (mine.len() * std::mem::size_of::<Value>()) as u64;
                if turf {
                    self.slot_stats.turf_copies += 1;
                }
                obj.base = mine.into();
                obj.own = Vec::new();
            }
        }
    }

    pub fn obj(&self, o: ObjId) -> &Obj {
        &self.objects[o.0 as usize]
    }

    pub fn obj_mut(&mut self, o: ObjId) -> &mut Obj {
        self.obj_gen += 1;
        &mut self.objects[o.0 as usize]
    }

    /// `c`'s contents changed: its handed-out list (and, for a turf, its area's) is built again on the next read.
    pub(crate) fn contents_touched(&mut self, c: ObjId) {
        self.contents_fresh.remove(&c);
        if self.obj(c).pos[2] != 0 {
            if let Some(a) = self.obj(c).loc {
                self.contents_fresh.remove(&a);
            }
        }
    }

    /// Move `o` into `to` (or out of the world). Updates both contents lists.
    /// Set the loc of an object that is attached rather than contained (an /image): it leaves any contents list it was in and
    /// joins none.
    pub fn attach_loc(&mut self, o: ObjId, to: Option<ObjId>) {
        if let Some(old) = self.obj(o).loc {
            if self.obj(old).contents.contains(&o) {
                self.contents_touched(old);
                let c = &mut self.obj_mut(old).contents;
                if let Some(at) = c.iter().rposition(|x| *x == o) {
                    c.remove(at);
                }
            }
        }
        self.obj_mut(o).loc = to;
    }

    pub fn relocate(&mut self, o: ObjId, to: Option<ObjId>) {
        if self.map_live {
            self.map_note(o);
        }
        let sight = self.sight_relevant(o);
        let from = self.obj(o).loc;
        if !self.contents_fresh.is_empty() {
            for c in [from, to].into_iter().flatten() {
                self.contents_touched(c);
            }
        }
        if let Some(old) = from {
            let c = &mut self.obj_mut(old).contents;
            // From the end: what moves is most often what came last (a new z-level's turfs leaving its area for a template's).
            if let Some(at) = c.iter().rposition(|x| *x == o) {
                c.remove(at);
                // A `contents` list handed out for the old place follows at once: it is a live view (host corpus `lt_views`).
                if let Some(l) = self.live_contents_list(old) {
                    if let Some(mut list) = self.lists.get_mut(l) {
                        if list.items.get(at).is_some_and(|v| matches!(v, Value::Obj(x) if *x == o)) {
                            list.remove_at(at);
                        } else {
                            list.remove_value(&Value::Obj(o));
                        }
                    }
                }
            }
        }
        // A container holds what it contains (host corpus `lt_atom_loc`: an obj on a turf has a count of 2 with one local).
        match (from, to) {
            (None, Some(_)) => self.lists.rc.inc_obj(o),
            (Some(_), None) => self.lists.rc.dec_obj(o),
            _ => {}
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
            if let Some(l) = self.live_contents_list(new) {
                let n = self.obj(new).contents.len();
                if let Some(mut list) = self.lists.get_mut(l) {
                    // In step with `contents` (same length before the move): the same place; otherwise the next read rebuilds it.
                    if list.len() + 1 == n {
                        match at {
                            Some(i) => list.insert(i, Value::Obj(o)),
                            None => list.push(Value::Obj(o)),
                        }
                    }
                }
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

    /// The `contents` list handed out for `holder`, when it is kept in step with each move (not an area's: its list also holds
    /// what stands on its turfs, and is rebuilt on read).
    fn live_contents_list(&self, holder: ObjId) -> Option<rustydream_bvm::ListId> {
        let l = self.obj(holder).contents_list?;
        if self.obj(holder).pos[2] == 0 && self.is_type(holder, self.roots.area) {
            return None;
        }
        Some(l)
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

/// One mover's walk: the step builtin it repeats (`StepTo`, `Step`, ...), its target (an object, or the direction of `walk()`),
/// the `min`/`max` of `walk_to`/`walk_away`, the lag in deciseconds and the world time of its next step.
#[derive(Clone, Debug)]
pub struct Walk {
    pub step: &'static str,
    pub target: Value,
    pub limit: Option<Value>,
    pub lag: f32,
    pub next: f32,
}

impl World {
    /// `world.tick_usage`: percent of `tick_lag` of real time spent since the current tick began.
    pub fn tick_usage(&self) -> f32 {
        // A digest run's clock is deterministic (`digest.rs`): no real time leaks into the program.
        if self.digest.is_some() {
            return 0.0;
        }
        let lag_ms = if self.image.world.tick_lag_ms == 0 { 100.0 } else { self.image.world.tick_lag_ms as f64 };
        (self.tick_started.elapsed().as_secs_f64() * 1000.0 / lag_ms * 100.0) as f32
    }

    /// The scheduler moved the clock to a new tick: the tick meter starts again.
    pub fn begin_tick(&mut self) {
        self.last_tick_usage = self.tick_usage();
        self.tick_started = std::time::Instant::now();
        // Every client's input budget is whole again (`net.rs`, round-robin drain).
        if let Some(net) = self.net.as_mut() {
            net.inbox.new_tick();
        }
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
        let base = self.defaults_of(ty);
        let pre = self.types.info(ty).pre;
        self.release_slots(t, base);
        let turf = self.obj_mut(t);
        turf.ty = Some(ty);
        turf.pre = pre;
        turf.vars_list = None;
        self.turfs_replaced += 1;
        self.sight_touch_turf(t);
        if self.map_live {
            self.map_note(t);
        }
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
                            self.contents_fresh.remove(&a);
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
                        self.contents_fresh.remove(&a);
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
