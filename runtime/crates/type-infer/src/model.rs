//! Storage locations, their inferred value sets, and the whole-program fixpoint (`runtime/docs/type_inference.md`).
//!
//! A location is a field (every declaration of one name on one root type and its subtypes), a builtin variable name, a
//! global, `usr`, and per proc: its return value, `src`, `.`, each argument and each local. Its value is the join of every
//! value any write in the program, the constant initial values, and the host can store into it. Procs are interpreted
//! (`interp.rs`) until no location grows; a proc is analysed again when a location it read grew.

use std::collections::{HashMap, VecDeque};
use std::time::Instant;

use rustydream_image::{Const, ProcOwner, ProgramImage};

use crate::hier::{Fields, Hier, Procs, name_key};
use crate::lattice::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Loc {
    Field(u32),
    Builtin(u32),
    Global(u32),
    Usr,
    Ret(u32),
    Src(u32),
    Dot(u32),
    Arg(u32, u32),
    Local(u32, u32),
    /// A wide call's shared slot (`Model::wide_group`): group, slot (0 return, 1 `src`, 2.. arguments, the last one the
    /// arguments past every member's parameters).
    Sink(u32, u32),
    /// A list cell's items (section 2a).
    Items(u32),
    /// A list cell's associated values (`L[k]` for a key `k`, an alist's values).
    Values(u32),
    /// The arguments a proc is passed past its declared parameters (what `args` holds there).
    Extra(u32),
    /// The join of a set of fields a by-name read can reach (`Model::agg`).
    Agg(u32),
}

/// Why a followed list stopped being followed (its elements became unknown; section 2a).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ListEsc {
    /// Stored into a list the analysis does not follow (an element of a host result, a decoded list, an escaped list).
    IntoUntrackedList,
    /// Passed to a native (`call_ext`).
    NativeCall,
    /// Passed to a call whose target is not followed (a dynamic call with no known target).
    UnfollowedCall,
    /// The elements of a list that escaped (a list inside one).
    Contained,
    /// Stored by name into more than `BYNAME_FOLLOW` fields at once (a by-name site no bound narrows): followed no further.
    ByNameStore,
}

/// A by-name store reaching more fields than this escapes the lists it stores instead of following them into each field.
pub const BYNAME_FOLLOW: usize = 256;

/// Calls with more targets than this go through a shared group (`Model::wide_group`) instead of entering each target.
pub const WIDE_CALL: usize = 64;

/// The targets of wide calls that reach the same set, with the slots they share: a call writes `src` and its arguments
/// into the group's slots, which forward to every member's (each slot grows a bounded number of times); every member's
/// return value feeds the group's return slot.
pub struct WideGroup {
    pub members: std::rc::Rc<[u32]>,
    /// Slot locations: return, `src`, then one per argument position.
    pub slots: Vec<u32>,
}

/// Where a value that is not followed further comes from (the root of an "unknown").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Cat {
    /// A parameter of a proc the host, a verb, the client or a native calls: its arguments come from outside.
    HostParam,
    /// Arguments passed through `arglist()` or by name (`new T(a = 1)`, `call(...)(arglist(L))`).
    ArglistParam,
    /// A call whose target is a proc value or name computed at run time (`call(x)()`, `call(o, name)()`).
    DynamicCall,
    /// An element read out of a list (lists are not followed element by element).
    ListElement,
    /// A builtin variable the host owns (`loc`, `name`, `icon`, `world.time`, ...).
    BuiltinVar,
    /// The result of a built-in operation or host proc the analysis gives no kind (a native, `pick()`, `locate()`, ...).
    HostResult,
    /// The value of an operator overload or of the host's operator (an object operand of `+`, `[]`, `++`, ...).
    Operator,
    /// `S[key] >> x` and other savefile reads.
    Savefile,
    /// `json_decode`, `params2list`, `text2path`.
    Decode,
    /// The receiver of a call or a field the analysis knows nothing about (`usr`, `world`'s builtins, `args`).
    Frame,
    /// An instruction no rule covers (reported; should be none).
    Unhandled,
}

pub const ROOT: u32 = 0x8000_0000;
pub const NOPROV: u32 = u32::MAX;

/// An escape site: a write or call by a name or value the code computes at run time.
#[derive(Clone, Debug)]
pub struct Escape {
    pub kind: EscKind,
    pub proc: u32,
    pub pc: u32,
    /// The receiver's class (`ANY`: unknown).
    pub class: u32,
    /// The kind of the value written.
    pub value: AVal,
    /// The value when the site was first met (tracing: what started a cascade).
    pub first: AVal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum EscKind {
    /// `D.vars[name] = x` with a name the analysis cannot bound.
    VarsByName,
    /// `L[name] = x` into a list the analysis does not follow (an element, a host result), which may be an object's or
    /// the global `vars` list once one escaped into a container: writes every variable by name.
    UntrackedListByName,
    /// `D.vars[name] = x` where the name is always one of the program's literal texts (reaches only fields a literal
    /// names).
    VarsByLiteralName,
    /// `global.vars[name] = x` with a name the analysis cannot bound.
    GlobalVarsByName,
    /// `x.name = v` where `x` can be any object: the write reaches every field of that name.
    UnknownReceiverWrite,
    /// `call(o, name)(...)` / `call(path)(...)` with a name or proc value the analysis cannot bound.
    DynamicCall,
    /// A native (Verdigris) writing a DM variable by name.
    NativeWrite,
}

/// A proven declared kind (`typed.rs`): the value bits it allows (null included) and, with `OBJ`, the classes (`ANY`: any class).
#[derive(Clone, Debug)]
pub struct Cap {
    pub bits: u16,
    pub classes: Vec<u32>,
}

pub struct Model<'a> {
    /// Debug tracing: arglist call analyses whose named-argument package was bound entry by entry, and those joined into every parameter.
    pub calls_bound: u64,
    pub calls_packed: u64,
    pub image: &'a ProgramImage,
    pub hier: Hier,
    pub fields: Fields,
    pub procs: Procs,
    pub locs: Vec<Loc>,
    pub vals: Vec<AVal>,
    /// Per location: the provenance of the value whose join last grew it (a location index or `ROOT | root`).
    pub why: Vec<u32>,
    /// Per location: grown through an unknown receiver's name (the write spread over every field of the name).
    pub spread: Vec<bool>,
    pub readers: Vec<Vec<u32>>,
    pub roots: Vec<(Cat, u32, u32)>,
    root_index: HashMap<(Cat, u32, u32), u32>,
    pub field_loc: Vec<u32>,
    pub global_loc: Vec<u32>,
    /// What the by-name stores wrote into each set of fields so far (`interp::index_write`).
    pub byname_written: HashMap<(usize, usize), AVal>,
    pub builtin_loc: HashMap<u32, u32>,
    pub usr_loc: u32,
    /// Per proc: the index of its return location; `src`, `.`, the arguments and the locals follow it.
    pub proc_base: Vec<u32>,
    pub global_by_name: HashMap<u32, u32>,
    pub host_root: Vec<bool>,
    pub escapes: Vec<Escape>,
    pub esc_seen: HashMap<(EscKind, u32, u32), usize>,
    /// The provenance of the name at a by-name site (escape index to a location or root), for the by-name site listing.
    pub esc_key: HashMap<usize, u32>,
    pub escaped_vars: bool,
    pub escaped_gvars: bool,
    /// A proc value that may be any proc (`text2path()`, `typesof()` of procs) reached a place the analysis does not follow: an
    /// opaque value's proc part is then any proc, not only the procs the program names (`lattice::AVal::OPAQUEV`).
    pub escaped_anyproc: bool,
    /// Tracing: where a proc value that may be any proc first escaped (proc, pc).
    pub anyproc_escapes: Vec<(u32, u32)>,
    /// Tracing: the first locations that took a proc value that may be any proc (location, proc, pc).
    pub anyproc_first: Vec<(u32, u32, u32, u32)>,
    /// Tracing: the sites that make a proc value that may be any proc (`typesof()`, `text2path()`), with the argument kinds.
    pub anyproc_sources: std::collections::BTreeMap<(u32, u32), AVal>,
    /// The literal beginnings of computed texts (`"set_[name]"` begins with `set_`), by `lattice::PFX` index.
    pub prefixes: Vec<Vec<u8>>,
    prefix_ids: HashMap<Vec<u8>, u32>,
    pub world_cls: u32,
    pub list_cls: u32,
    pub cls: HashMap<&'static str, u32>,
    pub name_texts: HashMap<Vec<u8>, u32>,
    /// Procs by key (`hier::name_key`), and the global procs by name.
    pub global_procs: HashMap<Vec<u8>, Vec<u32>>,
    pub all_procs: Vec<u32>,
    pub taken_procs: Vec<u32>,
    pub src_type: Vec<Option<u32>>,
    pub field_locs_cache: std::cell::RefCell<HashMap<(u32, u32), std::rc::Rc<[u32]>>>,
    pub all_fields_cache: std::cell::RefCell<HashMap<u32, std::rc::Rc<[u32]>>>,
    pub literal_fields_cache: std::cell::RefCell<HashMap<u32, std::rc::Rc<[u32]>>>,
    /// Variable names (text ids) equal to some literal text of the program.
    pub literal_names: std::collections::HashSet<u32>,
    /// Every literal text of the program.
    pub literal_texts: std::collections::HashSet<Vec<u8>>,
    /// The guard of a call named at run time (`guard`): its dispatch procs and the tables it reads.
    pub guard: crate::guard::Guard,
    /// Each guarded call site (proc, pc): whether its proc value was bounded without the guard (a proc reference, one name, a literal
    /// or a built name), or relies on it.
    pub guarded_sites: HashMap<(u32, u32), bool>,
    pub groups: Vec<WideGroup>,
    /// When each location last grew (`clock` ticks on every growth): a proc that read a location which grew during its own
    /// analysis (before it was registered as a reader) is analysed again.
    pub grew_at: Vec<u64>,
    pub clock: u64,
    /// Where an object's `vars` list escaped into a container or the host (proc, pc; `u32::MAX`, loc: a builtin var).
    pub vars_escapes: Vec<(u32, u32, AVal)>,
    /// Computed `global.vars[k]` reads whose key may be "vars" (proc, pc, key): each yields `global.vars` itself (tracing).
    pub gvars_reads: Vec<(u32, u32, AVal)>,
    /// Debug trace: the first locations that took a bound `vars` list or `global.vars` before it escaped (location, proc, pc), to find where
    /// one reaches an escape (`report::byname_sites`, `VarsFirst` rows).
    pub vars_first: Vec<(u32, u32, u32)>,
    pub group_by_set: HashMap<(u64, usize), u32>,
    /// Per proc: the wide groups it is a member of.
    pub groups_of: Vec<Vec<u32>>,
    pub unhandled: HashMap<String, u64>,
    /// Per list cell: its items and values locations (`u32::MAX` until the cell is first used).
    pub cell_items: Vec<u32>,
    pub cell_vals: Vec<u32>,
    /// Allocation sites: (proc, pc, tag) to cell.
    pub cell_sites: HashMap<(u32, u32, u32), u32>,
    /// Per proc: the cell of its `args` list; per representative cell with `CELL_ARGS`: the procs whose `args` it is.
    pub args_cell: HashMap<u32, u32>,
    pub args_of: HashMap<u32, Vec<u32>>,
    /// Per proc: the location of the arguments past its parameters.
    pub extra_loc: Vec<u32>,
    /// Host list variables (`contents`, ...): their pinned cell's set, by builtin name.
    pub pinned_sets: HashMap<u32, u32>,
    /// Proven declared kinds (the typed-locations sidecar, `typed::seed`): every value written to a capped location is met with its
    /// cap, so the solve starts from the build's store-rule proof instead of rediscovering it.
    pub caps: HashMap<u32, Cap>,
    /// Cells that stopped being followed, by reason and site (proc, pc), counting cells.
    pub list_escapes: HashMap<(ListEsc, u32, u32), u32>,
    /// Aggregates for by-name reads: the field set's key, its location; per member location, the aggregates it feeds.
    pub aggs: HashMap<Vec<u32>, u32>,
    pub agg_members: HashMap<u32, Vec<u32>>,
    /// The interpreter position a union or escape is attributed to.
    pub at: (u32, u32),
    pub stack_mismatch: u64,
    pub analyses: u64,
    pub elapsed: f64,
    pub dirty: Vec<bool>,
}

/// Names the host or a native calls on objects with arguments it supplies (`bworld`'s `call_sync` sites, `client.rs` verbs,
/// `net.rs` Topic, `map.rs` New(loc), `host.rs` Move, the movement and mouse hooks, Verdigris' `held_call_id` names).
pub const HOST_HOOKS: &[&str] = &[
    "New", "Del", "Login", "Logout", "Topic", "Move", "Enter", "Entered", "Exit", "Exited", "Cross", "Crossed", "Uncross",
    "Uncrossed", "Bump", "Click", "DblClick", "MouseDown", "MouseUp", "MouseDrag", "MouseDrop", "MouseEntered", "MouseExited",
    "MouseMove", "MouseWheel", "Stat", "Error", "Read", "Write", "Export", "Import", "IsBanned", "Reboot", "SetConfig",
    "GetConfig", "Profile", "OpenPort", "react", "handle_owner_label", "air_template", "byondapi_stack_trace",
];

/// Builtin variable names of every kind of object the host makes (`host.rs` `builtin_var_names`, client, world, list,
/// regex, matrix, sound, callee, datum).
pub const BUILTIN_VARS: &[&str] = &[
    "type", "parent_type", "tag", "vars", "name", "desc", "suffix", "text", "icon", "icon_state", "overlays", "underlays", "dir",
    "visibility", "luminosity", "opacity", "density", "layer", "gender", "mouse_over_pointer", "mouse_drag_pointer",
    "mouse_drop_pointer", "mouse_drop_zone", "verbs", "contents", "invisibility", "infra_luminosity", "pixel_x", "pixel_y",
    "mouse_opacity", "pixel_z", "override", "maptext", "maptext_width", "maptext_height", "transform", "alpha", "color",
    "blend_mode", "appearance", "maptext_x", "maptext_y", "plane", "appearance_flags", "pixel_w", "filters", "render_source",
    "render_target", "icon_w", "icon_z", "animate_movement", "loc", "x", "y", "z", "screen_loc", "pixel_step_size", "bounds",
    "locs", "step_x", "step_y", "step_size", "bound_x", "bound_y", "bound_width", "bound_height", "glide_size", "vis_contents",
    "vis_locs", "vis_flags", "particles", "pixloc", "sight", "client", "group", "ckey", "key", "see_in_dark", "see_invisible",
    "see_infrared", "len", "address", "authenticate", "byond_version", "byond_build", "command_text", "computer_id",
    "connection", "control_freak", "default_verb_category", "edge_limit", "eye", "fps", "images", "inactivity", "lazy_eye",
    "mob", "mouse_pointer_icon", "perspective", "preload_rsc", "screen", "script", "show_map", "show_popup_menus",
    "show_verb_panel", "statobj", "statpanel", "tick_lag", "timezone", "view", "virtual_eye", "tooltips", "area",
    "cache_lifespan", "cpu", "executor", "game_state", "host", "hub", "hub_password", "icon_size", "internet_address", "log",
    "loop_checks", "map_cpu", "map_format", "maxx", "maxy", "maxz", "movement_mode", "params", "port", "process", "realtime",
    "reachable", "sleep_offline", "status", "system_type", "tick_usage", "time", "timeofday", "turf", "url", "version",
    "a", "b", "c", "d", "e", "f", "index", "match", "group", "flags", "next", "file", "repeat", "wait", "channel", "volume",
    "frequency", "pan", "priority", "falloff", "environment", "echo", "offset", "atom", "proc", "line", "src", "usr", "args",
    "caller", "byond_status", "map_tick_usage", "visibility",
];

/// DM fields a Verdigris native writes by name (`write_var_id`): always a number or null.
pub const NATIVE_FIELDS: &[&str] = &["_extools_pointer_gasmixture", "_extools_generation_gasmixture"];

pub fn const_kind(c: &Const) -> AVal {
    match c {
        Const::Null | Const::Hidden(_) => AVal::NULLV,
        Const::Number(_) => AVal::NUMV,
        Const::Str(s) => AVal::text(s.0),
        Const::Resource(_) => AVal::bits(RES),
        Const::Type { ty, .. } => AVal::ty(ty.0),
        Const::Primitive(t) => AVal::ty(PRIM | *t as u32),
        Const::Proc(p) => AVal::proc(p.0),
        Const::Instance(_) => AVal::bits(INST),
        Const::GlobalVars(_) => AVal::bits(GVARS),
    }
}

impl<'a> Model<'a> {
    pub fn new(image: &'a ProgramImage) -> Model<'a> {
        Model::new_with(image, true)
    }

    /// `lists`: follow list elements (section 2a); off, every list is the untracked `{TOP}` (the earlier analysis).
    pub fn new_with(image: &'a ProgramImage, lists: bool) -> Model<'a> {
        let hier = Hier::new(image);
        hier.cells.borrow_mut().on = lists;
        let fields = Fields::new(image, &hier);
        let procs = Procs::new(image);
        let name_texts: HashMap<Vec<u8>, u32> = image.strings.iter().enumerate().map(|(i, s)| (s.clone(), i as u32)).collect();
        let mut m = Model {
            image,
            hier,
            fields,
            procs,
            locs: Vec::new(),
            vals: Vec::new(),
            why: Vec::new(),
            spread: Vec::new(),
            readers: Vec::new(),
            roots: Vec::new(),
            root_index: HashMap::new(),
            field_loc: Vec::new(),
            global_loc: Vec::new(),
            byname_written: HashMap::new(),
            calls_bound: 0,
            calls_packed: 0,
            builtin_loc: HashMap::new(),
            usr_loc: 0,
            proc_base: Vec::new(),
            global_by_name: HashMap::new(),
            host_root: Vec::new(),
            escapes: Vec::new(),
            esc_seen: HashMap::new(),
            vars_first: Vec::new(),
            esc_key: HashMap::new(),
            escaped_vars: false,
            escaped_gvars: false,
            escaped_anyproc: false,
            anyproc_escapes: Vec::new(),
            anyproc_first: Vec::new(),
            anyproc_sources: Default::default(),
            prefixes: Vec::new(),
            prefix_ids: HashMap::new(),
            world_cls: ANY,
            list_cls: ANY,
            cls: HashMap::new(),
            name_texts,
            global_procs: HashMap::new(),
            all_procs: (0..image.procs.len() as u32).collect(),
            taken_procs: Vec::new(),
            src_type: vec![None; image.procs.len()],
            field_locs_cache: Default::default(),
            all_fields_cache: Default::default(),
            literal_fields_cache: Default::default(),
            literal_names: Default::default(),
            literal_texts: Default::default(),
            guard: crate::guard::Guard::new(image),
            guarded_sites: HashMap::new(),
            groups: Vec::new(),
            grew_at: Vec::new(),
            clock: 0,
            vars_escapes: Vec::new(),
            gvars_reads: Vec::new(),
            group_by_set: HashMap::new(),
            groups_of: vec![Vec::new(); image.procs.len()],
            unhandled: HashMap::new(),
            cell_items: Vec::new(),
            cell_vals: Vec::new(),
            cell_sites: HashMap::new(),
            args_cell: HashMap::new(),
            args_of: HashMap::new(),
            extra_loc: Vec::new(),
            pinned_sets: HashMap::new(),
            caps: HashMap::new(),
            list_escapes: HashMap::new(),
            aggs: HashMap::new(),
            agg_members: HashMap::new(),
            at: (u32::MAX, 0),
            stack_mismatch: 0,
            analyses: 0,
            elapsed: 0.0,
            dirty: vec![false; image.procs.len()],
        };
        for p in ["/world", "/client", "/image", "/matrix", "/icon", "/regex", "/sound", "/atom", "/atom/movable", "/obj", "/mob", "/turf", "/area", "/datum", "/mutable_appearance", "/savefile", "/database", "/database/query", "/callee", "/list", "/alist", "/generator", "/vector", "/particles", "/filter"] {
            if let Some(&t) = m.hier.by_path.get(p.as_bytes()) {
                m.cls.insert(p, t);
            }
        }
        m.world_cls = m.cls.get("/world").copied().unwrap_or(ANY);
        m.taken_procs = (0..image.procs.len() as u32).filter(|&p| m.procs.taken[p as usize]).collect();
        // Variable names some literal text of the program spells (what a by-name write with a literal key can reach).
        let mut lits: std::collections::HashSet<&[u8]> = std::collections::HashSet::new();
        let mut lit = |c: &Const| {
            if let Const::Str(id) = c {
                lits.insert(image.string(*id));
            }
        };
        for d in &image.procs {
            // A switch's case constants (`Switch`, `SwitchRange`) are compared with the subject and never become a value, so they name no
            // variable a by-name write can reach (the generated `set_var_by_name()` spells every variable name as a case).
            for insn in d.code.iter().filter(|i| !matches!(i.opcode, 0x78 | 0x7a)) {
                for o in &insn.operands {
                    if let rustydream_image::Operand::Value(v) = o {
                        lit(&v.constant);
                    }
                }
            }
            for prm in &d.params {
                lit(&prm.default);
            }
        }
        for t in &image.types {
            t.var_decls.iter().for_each(|d| lit(&d.default));
            t.var_defaults.iter().for_each(|(_, c)| lit(c));
        }
        for g in &image.globals {
            lit(&g.default);
        }
        let mut names: Vec<u32> = m.fields.fields.iter().map(|f| f.name.0).collect();
        names.extend(image.globals.iter().map(|g| g.name.0));
        names.extend(m.name_texts.values().copied());
        for n in names {
            if lits.contains(image.string(rustydream_image::StrId(n))) {
                m.literal_names.insert(n);
            }
        }
        m.literal_texts = lits.into_iter().map(|t| t.to_vec()).collect();
        m.build_locs();
        m
    }

    pub fn cls_of(&self, path: &str) -> u32 {
        self.cls.get(path).copied().unwrap_or(ANY)
    }

    fn add_loc(&mut self, l: Loc, v: AVal) -> u32 {
        self.locs.push(l);
        self.vals.push(v);
        self.grew_at.push(0);
        self.why.push(NOPROV);
        self.spread.push(false);
        self.readers.push(Vec::new());
        self.locs.len() as u32 - 1
    }

    pub fn root(&mut self, cat: Cat, proc: u32, pc: u32) -> u32 {
        if let Some(&r) = self.root_index.get(&(cat, proc, pc)) {
            return ROOT | r;
        }
        let r = self.roots.len() as u32;
        self.roots.push((cat, proc, pc));
        self.root_index.insert((cat, proc, pc), r);
        ROOT | r
    }

    /// A class whose `istype()` admits only its objects: not one of the host's special kinds (an image, a sound, an icon, a list,
    /// ...), whose values may be appearances, resources or lists.
    pub fn plain_class(&self, t: u32) -> bool {
        if t == ANY || t & PRIM != 0 {
            return false;
        }
        if let Some(&atom) = self.cls.get("/atom") {
            if self.hier.is_sub(t, atom) {
                return true;
            }
        }
        let Some(&datum) = self.cls.get("/datum") else { return false };
        if t == datum || !self.hier.is_sub(t, datum) {
            return false;
        }
        !["/image", "/sound", "/icon", "/matrix", "/mutable_appearance", "/particles", "/regex", "/savefile", "/database", "/database/query", "/callee", "/list", "/alist", "/generator", "/vector", "/filter", "/world", "/client"]
            .iter()
            .any(|b| self.cls.get(b).is_some_and(|&c| self.hier.is_sub(t, c)))
    }

    /// The text value "a text that begins with `pre`" (`lattice::PFX`); an empty beginning is any text.
    pub fn prefix_text(&mut self, pre: &[u8]) -> AVal {
        if pre.is_empty() {
            return AVal::STRV;
        }
        if let Some(&i) = self.prefix_ids.get(pre) {
            return AVal::text(PFX + i);
        }
        let i = self.prefixes.len() as u32;
        if PFX + i + 1 >= NOT_VARS.min(0x5000_0000) {
            return AVal::STRV;
        }
        self.prefixes.push(pre.to_vec());
        self.prefix_ids.insert(pre.to_vec(), i);
        AVal::text(PFX + i)
    }

    /// The literal beginning a text field holds, if it is a prefix (`lattice::PFX`).
    pub fn prefix_of(&self, s: u32) -> Option<&[u8]> {
        is_prefix(s).then(|| self.prefixes.get((s - PFX) as usize).map(|v| v.as_slice())).flatten()
    }

    pub fn opaque(&self) -> AVal {
        let mut v = AVal::OPAQUEV;
        if self.escaped_vars {
            v.bits |= VARS;
        }
        if self.escaped_gvars {
            v.bits |= GVARS;
        }
        if self.escaped_anyproc {
            v.p = ANY;
        }
        v
    }

    fn build_locs(&mut self) {
        let image = self.image;
        for (i, g) in image.globals.iter().enumerate() {
            self.global_by_name.insert(g.name.0, i as u32);
        }
        for i in 0..self.fields.fields.len() {
            let f = &self.fields.fields[i];
            let mut v = AVal::BOT;
            for (_, c) in &f.defaults {
                v = self.hier.join(v, const_kind(c));
            }
            let l = self.add_loc(Loc::Field(i as u32), v);
            self.field_loc.push(l);
        }
        for (i, g) in image.globals.iter().enumerate() {
            let l = self.add_loc(Loc::Global(i as u32), const_kind(&g.default));
            self.global_loc.push(l);
            if self.vals[l as usize].has(VARS | GVARS) {
                // Debug trace: a global whose initial value is a `vars` list (`VarsFirst` rows, "(seed)").
                self.vars_first.push((l, u32::MAX, 0));
            }
        }
        // A `var/global` declared on a type is the global of that name.
        for i in 0..self.fields.fields.len() {
            let f = &self.fields.fields[i];
            if f.is_static {
                if let Some(&g) = self.global_by_name.get(&f.name.0) {
                    let gl = self.global_loc[g as usize];
                    let fv = self.vals[self.field_loc[i]as usize];
                    self.vals[gl as usize] = self.hier.join(self.vals[gl as usize], fv);
                    self.field_loc[i] = gl;
                }
            }
        }
        // Fields a native writes by name: number or null, from the host.
        for n in NATIVE_FIELDS {
            let Some(&name) = self.name_texts.get(n.as_bytes()) else { continue };
            for i in 0..self.fields.fields.len() {
                if self.fields.fields[i].name.0 != name {
                    continue;
                }
                let l = self.field_loc[i];
                let r = self.root(Cat::HostResult, name, 0);
                self.vals[l as usize] = self.capped(l, self.hier.join(self.vals[l as usize], AVal::bits(NUM | NULL)));
                self.why[l as usize] = r;
                self.note_escape(EscKind::NativeWrite, u32::MAX, 0, self.fields.fields[i].root, AVal::bits(NUM | NULL));
            }
        }
        let names: Vec<u32> = BUILTIN_VARS.iter().filter_map(|n| self.name_texts.get(n.as_bytes()).copied()).collect();
        for n in names {
            if self.builtin_loc.contains_key(&n) {
                continue;
            }
            let r = self.root(Cat::BuiltinVar, n, 0);
            let mut v = self.opaque();
            // A host list variable: its own pinned cell (what the host keeps there), not any list.
            if let Some(seed) = self.pinned_seed(image.string(rustydream_image::StrId(n))) {
                let c = self.new_cell(CELL_PINNED);
                let (il, _) = self.cell_locs(c);
                self.vals[il as usize] = seed;
                self.why[il as usize] = r;
                let set = self.hier.cells.borrow_mut().single(c);
                self.pinned_sets.insert(n, set);
                v.lst = set;
            }
            let l = self.add_loc(Loc::Builtin(n), v);
            self.why[l as usize] = r;
            self.builtin_loc.insert(n, l);
        }
        let r = self.root(Cat::Frame, 0, 0);
        self.usr_loc = self.add_loc(Loc::Usr, AVal::obj(ANY).with(NULL));
        self.why[self.usr_loc as usize] = r;
        // The type each generated proc runs on: a type's initializer, a map instance's override proc.
        for (t, def) in image.types.iter().enumerate() {
            if let Some(p) = def.initializer {
                self.src_type[p.index()] = Some(t as u32);
            }
        }
        for inst in &image.instances {
            if let Some(p) = inst.init {
                self.src_type[p.index()] = Some(inst.ty.0);
            }
        }
        let hooks: Vec<Vec<u8>> = HOST_HOOKS.iter().map(|h| name_key(h.as_bytes())).collect();
        let client = self.cls_of("/client");
        let turf = self.cls_of("/turf");
        let matrix = self.cls_of("/matrix");
        for (i, d) in image.procs.iter().enumerate() {
            let path = d.path.map(|p| image.string(p).to_vec()).unwrap_or_default();
            let owner = match d.owner {
                ProcOwner::Type(t) => Some(t.0),
                _ => None,
            };
            if owner.is_none() && path.starts_with(b"/proc/") {
                self.global_procs.entry(name_key(&path[6..])).or_default().push(i as u32);
            }
            let world_proc = owner.is_none() && path.starts_with(b"/world/");
            let name = d.name.map(|n| name_key(image.string(n))).unwrap_or_default();
            let is_hook = hooks.contains(&name) || name.starts_with(b"operator");
            let root = d.is_verb
                || world_proc
                || owner.is_some_and(|o| (self.world_cls != ANY && self.hier.is_sub(o, self.world_cls)) || (client != ANY && self.hier.is_sub(o, client)))
                || is_hook;
            self.host_root.push(root);
            let base = self.locs.len() as u32;
            self.proc_base.push(base);
            self.add_loc(Loc::Ret(i as u32), AVal::BOT);
            let src = match (owner, self.src_type[i]) {
                (Some(o), _) => AVal::obj(o),
                (None, Some(t)) => AVal::obj(t),
                (None, None) if world_proc => AVal::obj(self.world_cls).with(NULL),
                (None, None) if matches!(d.owner, ProcOwner::Generated) => AVal::obj(ANY).with(NULL),
                _ => AVal::NULLV,
            };
            self.add_loc(Loc::Src(i as u32), src);
            self.add_loc(Loc::Dot(i as u32), AVal::NULLV);
            for (a, p) in d.params.iter().enumerate() {
                let mut v = AVal::BOT;
                let mut why = NOPROV;
                if root {
                    // `New(loc)` from the map loader passes the turf; a `/matrix` New and every other hook take what the host gives.
                    if name == b"New" && a == 0 && owner.is_some_and(|o| matrix == ANY || !self.hier.is_sub(o, matrix)) && !d.is_verb {
                        v = AVal::obj(turf).with(NULL);
                    } else {
                        v = self.opaque();
                        why = self.root(Cat::HostParam, i as u32, 0);
                    }
                    v = self.hier.join(v, const_kind(&p.default));
                }
                let l = self.add_loc(Loc::Arg(i as u32, a as u32), v);
                self.why[l as usize] = why;
            }
            for (a, l) in d.locals.iter().enumerate() {
                self.add_loc(Loc::Local(i as u32, a as u32), const_kind(&l.default));
            }
            // A host-called proc can be passed more arguments than it declares.
            let extra = if root { self.opaque() } else { AVal::BOT };
            let el = self.add_loc(Loc::Extra(i as u32), extra);
            if root {
                self.why[el as usize] = self.root(Cat::HostParam, i as u32, 0);
            }
            self.extra_loc.push(el);
        }
    }

    pub fn ret_loc(&self, p: u32) -> u32 {
        self.proc_base[p as usize]
    }
    pub fn src_loc(&self, p: u32) -> u32 {
        self.proc_base[p as usize] + 1
    }
    pub fn dot_loc(&self, p: u32) -> u32 {
        self.proc_base[p as usize] + 2
    }
    pub fn arg_loc(&self, p: u32, i: u32) -> Option<u32> {
        let n = self.image.procs[p as usize].params.len() as u32;
        (i < n).then(|| self.proc_base[p as usize] + 3 + i)
    }
    pub fn local_loc(&self, p: u32, i: u32) -> Option<u32> {
        let d = &self.image.procs[p as usize];
        let (np, nl) = (d.params.len() as u32, d.locals.len() as u32);
        (i < nl).then(|| self.proc_base[p as usize] + 3 + np + i)
    }

    /// The builtin location of `name`, if it is a builtin name.
    pub fn builtin(&self, name: u32) -> Option<u32> {
        self.builtin_loc.get(&name).copied()
    }

    /// Every location `o.name` can be for an object `o` of class `c`.
    pub fn field_locs(&self, c: u32, name: u32) -> std::rc::Rc<[u32]> {
        if let Some(hit) = self.field_locs_cache.borrow().get(&(c, name)) {
            return hit.clone();
        }
        let mut out: Vec<u32> = Vec::new();
        if c == ANY || c & PRIM != 0 {
            if let Some(fs) = self.fields.by_name.get(&name) {
                out.extend(fs.iter().map(|&f| self.field_loc[f as usize]));
            }
            if let Some(b) = self.builtin(name) {
                out.push(b);
            }
        } else if let Some(f) = self.fields.resolve(&self.hier, c, name) {
            out.push(self.field_loc[f as usize]);
        } else {
            out.extend(self.fields.below(&self.hier, c, name).iter().map(|&f| self.field_loc[f as usize]));
            if let Some(b) = self.builtin(name) {
                out.push(b);
            }
        }
        out.sort_unstable();
        out.dedup();
        let rc: std::rc::Rc<[u32]> = out.into();
        self.field_locs_cache.borrow_mut().insert((c, name), rc.clone());
        rc
    }

    /// The fields of an object of class `c` whose name is one of the program's literal texts.
    pub fn literal_field_locs(&self, c: u32) -> std::rc::Rc<[u32]> {
        if let Some(hit) = self.literal_fields_cache.borrow().get(&c) {
            return hit.clone();
        }
        let all = self.all_field_locs(c);
        let out: Vec<u32> = all
            .iter()
            .copied()
            .filter(|&l| match self.locs[l as usize] {
                Loc::Field(f) => self.literal_names.contains(&self.fields.fields[f as usize].name.0),
                Loc::Builtin(n) => self.literal_names.contains(&n),
                Loc::Global(g) => self.literal_names.contains(&self.image.globals[g as usize].name.0),
                _ => true,
            })
            .collect();
        let rc: std::rc::Rc<[u32]> = out.into();
        self.literal_fields_cache.borrow_mut().insert(c, rc.clone());
        rc
    }

    /// Every field of an object of class `c` (a write by a name the code computes).
    pub fn all_field_locs(&self, c: u32) -> std::rc::Rc<[u32]> {
        if let Some(hit) = self.all_fields_cache.borrow().get(&c) {
            return hit.clone();
        }
        let mut out = Vec::new();
        for (i, f) in self.fields.fields.iter().enumerate() {
            if c == ANY || self.hier.is_sub(f.root, c) || self.hier.is_sub(c, f.root) {
                out.push(self.field_loc[i]);
            }
        }
        out.extend(self.builtin_loc.values().copied());
        out.sort_unstable();
        out.dedup();
        let rc: std::rc::Rc<[u32]> = out.into();
        self.all_fields_cache.borrow_mut().insert(c, rc.clone());
        rc
    }

    /// Join `v` (from `prov`) into location `l`. Returns true when it grew; the readers are queued.
    pub fn write(&mut self, l: u32, v: AVal, prov: u32, spread: bool, queue: &mut VecDeque<u32>) -> bool {
        if v.is_bot() {
            return false;
        }
        let mut v = v;
        if let Loc::Builtin(n) = self.locs[l as usize] {
            // A host variable copies a list it is assigned (`overlays = L`, `contents = L`): it keeps no reference to it.
            if v.has(LIST) {
                v.lst = self.pinned_sets.get(&n).copied().unwrap_or(TOP_SET);
            }
        }
        let old = self.vals[l as usize];
        let new = self.capped(l, self.hier.join(old, v));
        if new == old {
            return false;
        }
        if new.lst != old.lst && (AVal { lst: old.lst, ..new }) == old && {
            let mut c = self.hier.cells.borrow_mut();
            c.members(new.lst) == c.members(old.lst)
        } {
            // Only the id of the list cell set changed (its cells were unified since): the same set, nothing grew. The
            // readers of the absorbed cells' elements were requeued by `flush_cells`.
            self.vals[l as usize] = new;
            return false;
        }
        if !self.escaped_anyproc && new.has(PROC) && new.p == ANY && !(old.has(PROC) && old.p == ANY) && self.anyproc_first.len() < 40 {
            self.anyproc_first.push((l, self.at.0, self.at.1, prov));
        }
        if ((!self.escaped_vars && new.has(VARS) && !old.has(VARS)) || (!self.escaped_gvars && new.has(GVARS) && !old.has(GVARS)))
            && self.vars_first.len() < 400
        {
            self.vars_first.push((l, self.at.0, self.at.1));
        }
        self.vals[l as usize] = new;
        self.clock += 1;
        self.grew_at[l as usize] = self.clock;
        if prov != NOPROV && prov != l {
            self.why[l as usize] = prov;
        }
        if spread {
            self.spread[l as usize] = true;
        }
        // A builtin variable keeps no reference to a `vars` list: a host list variable (`contents`, `overlays`,
        // `verbs`, ...) copies what it is assigned, and the others take no list.
        for &r in &self.readers[l as usize] {
            if !self.dirty[r as usize] {
                self.dirty[r as usize] = true;
                queue.push_back(r);
            }
        }
        match self.locs[l as usize] {
            Loc::Ret(p) if !self.groups_of[p as usize].is_empty() => {
                for g in self.groups_of[p as usize].clone() {
                    let sink = self.groups[g as usize].slots[0];
                    self.write(sink, new, l, false, queue);
                }
            }
            Loc::Sink(g, slot) if slot >= 1 => {
                let members = self.groups[g as usize].members.clone();
                for &t in members.iter() {
                    // An argument past a member's parameters is one of its extra arguments.
                    let target = if slot == 1 { Some(self.src_loc(t)) } else { self.arg_loc(t, slot - 2).or(Some(self.extra_loc[t as usize])) };
                    let Some(target) = target else { continue };
                    let mut v = new;
                    if slot == 1 {
                        if let Some(o) = self.procs.owner[t as usize] {
                            // Only an object of the owner's type is a type proc's `src` (see `Interp::call`).
                            v = AVal { bits: v.bits & (OBJ | NULL), ..v }.norm();
                            if v.has(OBJ) {
                                v.obj = self.hier.meet(v.obj, o);
                            }
                        }
                    }
                    self.write(target, v, l, spread, queue);
                }
            }
            Loc::Items(c) => {
                let rep = self.hier.cells.borrow_mut().find(c);
                let flags = self.hier.cells.borrow_mut().flags_of(rep);
                if flags & CELL_ARGS != 0 {
                    // A store into a proc's `args` list writes its arguments.
                    for q in self.args_of.get(&rep).cloned().unwrap_or_default() {
                        for a in 0..self.image.procs[q as usize].params.len() as u32 {
                            let al = self.arg_loc(q, a).unwrap();
                            self.write(al, new, l, false, queue);
                        }
                        let el = self.extra_loc[q as usize];
                        self.write(el, new, l, false, queue);
                    }
                }
                if flags & CELL_PINNED != 0 {
                    // The host converts or copies what is stored into its lists.
                    self.escape_value(v, ListEsc::IntoUntrackedList, queue);
                }
            }
            Loc::Arg(p, _) | Loc::Extra(p) => {
                if let Some(&c) = self.args_cell.get(&p) {
                    let rep = self.hier.cells.borrow_mut().find(c);
                    if rep != TOP_CELL {
                        let (il, _) = self.cell_locs(rep);
                        self.write(il, new, l, false, queue);
                    }
                }
            }
            _ => {}
        }
        if let Some(aggs) = self.agg_members.get(&l).cloned() {
            for a in aggs {
                self.write(a, new, l, spread, queue);
            }
        }
        true
    }

    /// `v` met with location `l`'s proven kind, if it has one (`caps`): the bits outside the kind go, and an object class outside
    /// the kind's classes narrows to the classes under it (to nothing when none is).
    pub fn capped(&self, l: u32, v: AVal) -> AVal {
        let Some(cap) = self.caps.get(&l) else { return v };
        let mut r = AVal { bits: v.bits & cap.bits, ..v };
        if r.has(OBJ) {
            let h = &self.hier;
            if cap.classes.iter().any(|&c| c == ANY || (r.obj != ANY && h.is_sub(r.obj, c))) {
                // Already inside the kind.
            } else {
                let under: Vec<u32> = cap.classes.iter().copied().filter(|&c| r.obj == ANY || h.is_sub(c, r.obj)).collect();
                match under.split_first() {
                    Some((&first, rest)) => r.obj = rest.iter().fold(first, |a, &c| h.nca(a, c)),
                    None => r.bits &= !OBJ,
                }
            }
        }
        r.norm()
    }

    // ---- list cells (section 2a)

    /// The elements the host keeps in a host list variable, by name (`None`: not a host list).
    pub fn pinned_seed(&self, name: &[u8]) -> Option<AVal> {
        let atom = self.cls_of("/atom");
        Some(match name {
            b"contents" | b"vis_contents" | b"locs" | b"vis_locs" => AVal::obj(atom),
            b"verbs" => AVal::proc(ANY_TAKEN),
            b"screen" | b"images" => AVal::obj(ANY),
            b"overlays" | b"underlays" | b"filters" => AVal { bits: OPAQUE & !LIST, p: ANY_TAKEN, ..AVal::BOT }.with(OBJ).norm(),
            _ => return None,
        })
    }

    pub fn new_cell(&mut self, flags: u8) -> u32 {
        let c = self.hier.cells.borrow_mut().new_cell(flags);
        self.cell_locs(c);
        c
    }

    /// The items and values locations of cell `c` (made on first use).
    pub fn cell_locs(&mut self, c: u32) -> (u32, u32) {
        let i = c as usize;
        if self.cell_items.len() <= i {
            self.cell_items.resize(i + 1, u32::MAX);
            self.cell_vals.resize(i + 1, u32::MAX);
        }
        if self.cell_items[i] == u32::MAX {
            self.cell_items[i] = self.add_loc(Loc::Items(c), AVal::BOT);
            self.cell_vals[i] = self.add_loc(Loc::Values(c), AVal::BOT);
        }
        (self.cell_items[i], self.cell_vals[i])
    }

    /// The set of the cell allocated at (proc, pc, tag) (made on first use with `flags`); `{TOP}` when lists are not followed.
    pub fn alloc_set(&mut self, p: u32, pc: u32, tag: u32, flags: u8) -> u32 {
        if !self.hier.cells.borrow().on {
            return TOP_SET;
        }
        let c = match self.cell_sites.get(&(p, pc, tag)) {
            Some(&c) => c,
            None => {
                let c = self.new_cell(flags);
                self.cell_sites.insert((p, pc, tag), c);
                c
            }
        };
        self.hier.cells.borrow_mut().single(c)
    }

    /// The set of proc `p`'s `args` list: its items are the arguments and the extra arguments.
    pub fn args_set(&mut self, p: u32, queue: &mut VecDeque<u32>) -> u32 {
        if !self.hier.cells.borrow().on {
            return TOP_SET;
        }
        if let Some(&c) = self.args_cell.get(&p) {
            return self.hier.cells.borrow_mut().single(c);
        }
        let c = self.new_cell(CELL_ARGS);
        self.args_cell.insert(p, c);
        self.args_of.entry(c).or_default().push(p);
        let (il, _) = self.cell_locs(c);
        let mut v = AVal::BOT;
        for a in 0..self.image.procs[p as usize].params.len() as u32 {
            v = self.hier.join(v, self.vals[self.arg_loc(p, a).unwrap() as usize]);
        }
        v = self.hier.join(v, self.vals[self.extra_loc[p as usize] as usize]);
        self.write(il, v, NOPROV, false, queue);
        self.hier.cells.borrow_mut().single(c)
    }

    /// The representative cells of a list value's set.
    pub fn members(&self, v: AVal) -> Vec<u32> {
        if !v.has(LIST) {
            return Vec::new();
        }
        self.hier.cells.borrow_mut().members(v.lst)
    }

    pub fn requeue(&mut self, l: u32, queue: &mut VecDeque<u32>) {
        for i in 0..self.readers[l as usize].len() {
            let r = self.readers[l as usize][i];
            if !self.dirty[r as usize] {
                self.dirty[r as usize] = true;
                queue.push_back(r);
            }
        }
    }

    /// A value handed to something the analysis does not follow: a bound `vars` list there may come back from any opaque
    /// read, and a followed list there stops being followed (its cell joins the top cell).
    pub fn escape_value(&mut self, v: AVal, why: ListEsc, queue: &mut VecDeque<u32>) {
        if v.has(VARS) || v.has(GVARS) {
            if self.vars_escapes.len() < 64 && !self.vars_escapes.iter().any(|e| (e.0, e.1) == self.at) {
                self.vars_escapes.push((self.at.0, self.at.1, v));
            }
        }
        if v.has(VARS) {
            self.escape_vars(queue);
        }
        if v.has(GVARS) {
            self.escape_gvars(queue);
        }
        if v.has(PROC) && v.p == ANY && !self.escaped_anyproc {
            if self.anyproc_escapes.len() < 64 {
                self.anyproc_escapes.push(self.at);
            }
            self.escaped_anyproc = true;
            self.requeue_all(queue);
        }
        if v.has(LIST) {
            for c in self.members(v) {
                if c != TOP_CELL {
                    self.hier.cells.borrow_mut().union(c, TOP_CELL);
                    *self.list_escapes.entry((why, self.at.0, self.at.1)).or_default() += 1;
                }
            }
        }
    }

    /// Apply the unions and flag changes of the cells to their element locations.
    pub fn flush_cells(&mut self, queue: &mut VecDeque<u32>) {
        loop {
            let (pending, flagged) = {
                let mut c = self.hier.cells.borrow_mut();
                (std::mem::take(&mut c.pending), std::mem::take(&mut c.flagged))
            };
            if pending.is_empty() && flagged.is_empty() {
                break;
            }
            for (o, rep) in pending {
                let (oi, ov) = self.cell_locs(o);
                self.requeue(oi, queue);
                self.requeue(ov, queue);
                if let Some(ps) = self.args_of.remove(&o) {
                    self.args_of.entry(rep).or_default().extend(ps);
                }
                if rep == TOP_CELL {
                    // The elements of a list that stopped being followed are reachable from unknown code too.
                    let v = self.hier.join(self.vals[oi as usize], self.vals[ov as usize]);
                    self.escape_value(v, ListEsc::Contained, queue);
                } else {
                    let (ri, rv) = self.cell_locs(rep);
                    let (a, b) = (self.vals[oi as usize], self.vals[ov as usize]);
                    self.write(ri, a, oi, false, queue);
                    self.write(rv, b, ov, false, queue);
                    if self.hier.cells.borrow_mut().flags_of(rep) & CELL_ARGS != 0 {
                        // The items written before the union reach the arguments of every proc whose `args` this is now.
                        let items = self.vals[ri as usize];
                        for q in self.args_of.get(&rep).cloned().unwrap_or_default() {
                            for k in 0..self.image.procs[q as usize].params.len() as u32 {
                                let al = self.arg_loc(q, k).unwrap();
                                self.write(al, items, ri, false, queue);
                            }
                        }
                    }
                }
            }
            for (rep, gained) in flagged {
                if rep == TOP_CELL {
                    continue;
                }
                let (ri, rv) = self.cell_locs(rep);
                if gained & CELL_ALIST != 0 {
                    // A number-keyed store recorded as an item (`L[n] = v`) is a key and a value in an alist.
                    let items = self.vals[ri as usize];
                    self.write(ri, AVal::NUMV, NOPROV, false, queue);
                    self.write(rv, items, ri, false, queue);
                }
                self.requeue(ri, queue);
                self.requeue(rv, queue);
            }
        }
    }

    /// The location holding the join of the fields `locs` (a by-name read's targets), made on first use.
    pub fn agg(&mut self, locs: &[u32], queue: &mut VecDeque<u32>) -> u32 {
        if let Some(&a) = self.aggs.get(locs) {
            return a;
        }
        let id = self.aggs.len() as u32;
        let a = self.add_loc(Loc::Agg(id), AVal::BOT);
        self.aggs.insert(locs.to_vec(), a);
        let mut v = AVal::BOT;
        for &l in locs {
            v = self.hier.join(v, self.vals[l as usize]);
            self.agg_members.entry(l).or_default().push(a);
        }
        self.write(a, v, NOPROV, false, queue);
        a
    }

    /// The locations a by-name store or read of the variables of class `c` reaches: every variable of the class, or only the ones
    /// whose name is one of the program's literal texts when the name is always a literal text (`literal`).
    pub fn by_name_locs(&self, c: u32, literal: bool) -> std::rc::Rc<[u32]> {
        if literal {
            self.literal_field_locs(c)
        } else {
            self.all_field_locs(c)
        }
    }

    pub fn cls_of_path(&self, path: &str) -> u32 {
        self.hier.by_path.get(path.as_bytes()).copied().unwrap_or(ANY)
    }

    /// The shared group of a wide call's target set (made on first use: each member's parameters take their defaults, a
    /// call may pass fewer arguments).
    pub fn wide_group(&mut self, targets: &[u32], queue: &mut VecDeque<u32>) -> u32 {
        use std::hash::{Hash, Hasher};
        let mut hs = std::collections::hash_map::DefaultHasher::new();
        targets.hash(&mut hs);
        let key = (hs.finish(), targets.len());
        if let Some(&g) = self.group_by_set.get(&key) {
            return g;
        }
        let g = self.groups.len() as u32;
        let width = targets.iter().map(|&t| self.image.procs[t as usize].params.len()).max().unwrap_or(0);
        let mut ret = AVal::BOT;
        for &t in targets {
            ret = self.hier.join(ret, self.vals[self.ret_loc(t) as usize]);
        }
        let mut slots = Vec::with_capacity(width + 2);
        slots.push(self.add_loc(Loc::Sink(g, 0), ret));
        // `src`, one slot per argument position, and one for the arguments past every member's parameters.
        for i in 0..width + 2 {
            slots.push(self.add_loc(Loc::Sink(g, i as u32 + 1), AVal::BOT));
        }
        self.groups.push(WideGroup { members: targets.into(), slots });
        self.group_by_set.insert(key, g);
        for &t in targets {
            self.groups_of[t as usize].push(g);
            for i in 0..self.image.procs[t as usize].params.len() {
                let d = const_kind(&self.image.procs[t as usize].params[i].default);
                let l = self.arg_loc(t, i as u32).unwrap();
                self.write(l, d, NOPROV, false, queue);
            }
        }
        g
    }

    pub fn escape_vars(&mut self, queue: &mut VecDeque<u32>) {
        if self.escaped_vars {
            return;
        }
        self.escaped_vars = true;
        self.requeue_all(queue);
    }

    pub fn escape_gvars(&mut self, queue: &mut VecDeque<u32>) {
        if self.escaped_gvars {
            return;
        }
        self.escaped_gvars = true;
        self.requeue_all(queue);
    }

    fn requeue_all(&mut self, queue: &mut VecDeque<u32>) {
        // Every location seeded with the opaque set takes the bound lists too.
        let o = self.opaque();
        for i in 0..self.vals.len() {
            if self.vals[i].bits & OPAQUE == OPAQUE {
                self.vals[i] = self.capped(i as u32, self.hier.join(self.vals[i], o));
            }
        }
        for p in 0..self.dirty.len() {
            if !self.dirty[p] {
                self.dirty[p] = true;
                queue.push_back(p as u32);
            }
        }
    }

    pub fn note_escape(&mut self, kind: EscKind, proc: u32, pc: u32, class: u32, value: AVal) {
        match self.esc_seen.get(&(kind, proc, pc)) {
            Some(&i) => {
                let e = &mut self.escapes[i];
                e.class = self.hier.nca(e.class, class);
                e.value = self.hier.join(e.value, value);
            }
            None => {
                self.esc_seen.insert((kind, proc, pc), self.escapes.len());
                self.escapes.push(Escape { kind, proc, pc, class, value, first: value });
            }
        }
    }

    /// Records where the name of a by-name site came from (the first provenance that names a source).
    pub fn note_escape_key(&mut self, kind: EscKind, proc: u32, pc: u32, key_prov: u32) {
        if key_prov == NOPROV {
            return;
        }
        if let Some(&i) = self.esc_seen.get(&(kind, proc, pc)) {
            self.esc_key.entry(i).or_insert(key_prov);
        }
    }

    /// The root a provenance (a root or a location) traces to.
    pub fn prov_root(&self, prov: u32) -> Option<(Cat, u32, u32)> {
        if prov == NOPROV {
            None
        } else if prov & ROOT != 0 {
            Some(self.roots[(prov & !ROOT) as usize])
        } else {
            self.root_of(prov)
        }
    }

    /// Run to the fixpoint.
    pub fn solve(&mut self) {
        let t = Instant::now();
        let mut queue: VecDeque<u32> = VecDeque::new();
        for p in 0..self.image.procs.len() as u32 {
            self.dirty[p as usize] = true;
            queue.push_back(p);
        }
        let mut reads: Vec<Vec<u32>> = vec![Vec::new(); self.image.procs.len()];
        let mut interp = crate::interp::Interp::new();
        let mut last = Instant::now();
        let mut slow: Vec<(f64, u32)> = Vec::new();
        while let Some(p) = queue.pop_front() {
            self.dirty[p as usize] = false;
            self.analyses += 1;
            if last.elapsed().as_secs_f64() >= 10.0 {
                last = Instant::now();
                eprintln!("type-infer: solve: {:.0} s, {} analyses, {} queued", t.elapsed().as_secs_f64(), self.analyses, queue.len());
            }
            let one = Instant::now();
            let started = self.clock;
            let mut got = interp.run(self, p, &mut queue, None);
            self.flush_cells(&mut queue);
            got.sort_unstable();
            got.dedup();
            // Register the new reads.
            let old = &reads[p as usize];
            let mut merged = Vec::with_capacity(old.len().max(got.len()));
            let (mut i, mut j) = (0, 0);
            while i < old.len() || j < got.len() {
                if j >= got.len() || (i < old.len() && old[i] < got[j]) {
                    merged.push(old[i]);
                    i += 1;
                } else if i >= old.len() || got[j] < old[i] {
                    self.readers[got[j] as usize].push(p);
                    merged.push(got[j]);
                    j += 1;
                } else {
                    merged.push(old[i]);
                    i += 1;
                    j += 1;
                }
            }
            reads[p as usize] = merged;
            // A location this run read and that grew while it ran: the read may be stale.
            if got.iter().any(|&l| self.grew_at[l as usize] > started) && !self.dirty[p as usize] {
                self.dirty[p as usize] = true;
                queue.push_back(p);
            }
            let took = one.elapsed().as_secs_f64();
            if took > 0.05 {
                slow.push((took, p));
                if took > 0.5 && std::env::var_os("TYPE_INFER_TRACE").is_some() {
                    let d = &self.image.procs[p as usize];
                    eprintln!(
                        "type-infer: slow analysis {took:.2} s: {} ({} insns, {} locals, {} blocks run, {} call targets, {} reads)",
                        crate::hier::proc_label(self.image, rustydream_image::ProcId(p)),
                        d.code.len(),
                        d.locals.len(),
                        interp.stat_blocks,
                        interp.stat_targets,
                        got.len()
                    );
                }
            }
        }
        self.elapsed = t.elapsed().as_secs_f64();
        if std::env::var_os("TYPE_INFER_TRACE").is_some() {
            // Where the fixpoint spent its time: the slowest single proc analyses.
            slow.sort_by(|a, b| b.0.total_cmp(&a.0));
            let total: f64 = slow.iter().map(|s| s.0).sum();
            eprintln!("type-infer: {} proc analyses over 50 ms took {total:.1} s; slowest:", slow.len());
            for (took, p) in slow.iter().take(15) {
                eprintln!("  {took:.2} s  {}", crate::hier::proc_label(self.image, rustydream_image::ProcId(*p)));
            }
        }
    }

    pub fn loc_label(&self, l: u32) -> String {
        let image = self.image;
        let proc = |p: u32| crate::hier::proc_label(image, rustydream_image::ProcId(p));
        match self.locs[l as usize] {
            Loc::Field(f) => {
                let f = &self.fields.fields[f as usize];
                format!("{}/var/{}", crate::hier::type_label(image, f.root), image.text(f.name))
            }
            Loc::Builtin(n) => format!("builtin {}", image.text(rustydream_image::StrId(n))),
            Loc::Global(g) => format!("global {}", image.text(image.globals[g as usize].name)),
            Loc::Usr => "usr".into(),
            Loc::Ret(p) => format!("{} return", proc(p)),
            Loc::Sink(g, slot) => format!("wide call group {g} slot {slot}"),
            Loc::Src(p) => format!("{} src", proc(p)),
            Loc::Dot(p) => format!("{} .", proc(p)),
            Loc::Arg(p, i) => format!("{} arg {}", proc(p), image.text(image.procs[p as usize].params[i as usize].name)),
            Loc::Local(p, i) => format!("{} local {}", proc(p), image.text(image.procs[p as usize].locals[i as usize].name)),
            Loc::Items(c) => format!("list cell {c} items"),
            Loc::Values(c) => format!("list cell {c} values"),
            Loc::Extra(p) => format!("{} extra args", proc(p)),
            Loc::Agg(a) => format!("by-name read aggregate {a}"),
        }
    }

    /// The root an unknown location's value came from: follow `why` through locations.
    pub fn root_of(&self, l: u32) -> Option<(Cat, u32, u32)> {
        let mut cur = self.why[l as usize];
        let mut seen = 0;
        while cur != NOPROV {
            if cur & ROOT != 0 {
                return Some(self.roots[(cur & !ROOT) as usize]);
            }
            seen += 1;
            if seen > 64 {
                return None;
            }
            cur = self.why[cur as usize];
        }
        None
    }
}
