//! The world side of the map stream (`rustydream_server::mapfeed`): what changed on the map, published as one immutable
//! snapshot for every logged-in client.
//!
//! Only the world thread runs this. While a client is logged in (`World::map_live`), the write points mark what the map
//! may show differently: [`World::set_slot`] of an appearance variable (name, icon, icon_state, dir, layer, ...) on an atom on
//! the map, [`World::relocate`] (moves, deletion), [`World::replace_turf`]; a grid that grows rebuilds everything at the next publish (it compares the size). Nothing
//! else scans the map: [`World::map_publish`] (at the end of each burst of work, `Runner::idle_until`) turns the marked
//! objects into rows, rebuilds only the 16x16 chunks they touched, and hands each client a frame (the snapshot and its view).
//! Encoding and the per-client diff are the connection tasks' (server crate), on the tokio workers.
//!
//! Appearance ids are the world's: one table ([`rustydream_server::mapfeed::AppearanceTable`]), interned here, shared with the
//! connections; the login bootstrap names the same ids (`client.rs`).
//!
//! Trace: `BWORLD_MAP_TRACE=1` prints one line per publish that changed something (dirty count, chunks rebuilt, clients fed,
//! time on the world thread). [`MapNet::stats`] keeps the totals for tests and the latency report.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rustydream_bvm::{ObjId, Value};
use rustydream_image::{StrId, TypeId};
use rustydream_server::mapfeed::{AppearanceTable, ClientView, MapAtom, MapFrame, MapSnapshot};
use rustydream_server::{RuntimeAppearance, RuntimeAppearanceKind};

use crate::world::World;

/// The variables whose write changes how an atom is drawn (what [`World::atom_appearance`] reads, and `dir`).
const APPEARANCE_VARS: &[&[u8]] = &[
    b"name",
    b"desc",
    b"icon",
    b"icon_state",
    b"dir",
    b"text",
    b"opacity",
    b"density",
    b"luminosity",
    b"layer",
    b"plane",
    b"invisibility",
    b"pixel_x",
    b"pixel_y",
    b"pixel_w",
    b"pixel_z",
    b"alpha",
    b"color",
    b"blend_mode",
    b"appearance_flags",
];

/// Totals since the map went live.
#[derive(Clone, Copy, Debug, Default)]
pub struct MapStats {
    pub publishes: u64,
    /// Objects turned into rows (marked ones).
    pub rows_built: u64,
    pub chunks_rebuilt: u64,
    pub frames_fed: u64,
    /// World-thread time in [`World::map_publish`].
    pub busy: Duration,
}

pub struct MapNet {
    /// Appearance -> id in `table`.
    index: BTreeMap<RuntimeAppearance, u32>,
    pub table: Arc<AppearanceTable>,
    /// Ids of the appearance variable names.
    names: HashSet<StrId>,
    /// Per type: which slots hold an appearance variable.
    masks: HashMap<TypeId, Box<[bool]>>,
    /// Marked since the last publish, and the mark bits (by object id).
    dirty: Vec<ObjId>,
    marked: Vec<bool>,
    /// The grid grew (or the map just went live): rebuild every row.
    reset: bool,
    dims: [u16; 3],
    rows: HashMap<ObjId, MapAtom>,
    /// Members of each chunk, and the chunks to rebuild.
    members: Vec<Vec<ObjId>>,
    stale: Vec<bool>,
    chunks: Vec<Arc<[MapAtom]>>,
    turfs: Arc<[u32]>,
    turfs_changed: bool,
    snapshot: Option<Arc<MapSnapshot>>,
    seq: u64,
    /// Each client's last frame view, by `/client` object.
    views: HashMap<ObjId, ClientView>,
    /// Each client's screen as last read, and as last sent.
    screens: HashMap<ObjId, Arc<[MapAtom]>>,
    sent_screens: HashMap<ObjId, Arc<[MapAtom]>>,
    /// Mobs a client plays (their appearance carries the client flag and the client's verbs).
    client_mobs: HashMap<ObjId, ObjId>,
    pub stats: MapStats,
    trace: bool,
    /// World time of the last publish: views (`client.eye`, `client.view`, `client.mob`) are read again once per tick and
    /// when the client's mob or eye was marked.
    published_at: f32,
    /// Wall time of the last publish ([`MAP_PUBLISH_INTERVAL`]).
    last_publish: Option<Instant>,
    /// Each client's mob and eye as last read.
    view_src: HashMap<ObjId, (Option<ObjId>, Option<ObjId>)>,
}

/// Within a tick, marks wait at least this long after a publish before the next one: a burst of inputs is one publish, not
/// one per input (100 clients stepping made 16 000 publishes of 100 frames each in 10 s without it), and a step still
/// shows within 5 ms. Each new tick publishes at once.
pub const MAP_PUBLISH_INTERVAL: Duration = Duration::from_millis(5);

impl MapNet {
    fn new(world: &mut World) -> Self {
        let names = APPEARANCE_VARS.iter().map(|n| world.names.intern(n)).collect();
        MapNet {
            index: BTreeMap::new(),
            table: Arc::new(AppearanceTable::default()),
            names,
            masks: HashMap::new(),
            dirty: Vec::new(),
            marked: Vec::new(),
            reset: true,
            dims: [0; 3],
            rows: HashMap::new(),
            members: Vec::new(),
            stale: Vec::new(),
            chunks: Vec::new(),
            turfs: Arc::from(Vec::new()),
            turfs_changed: false,
            snapshot: None,
            seq: 0,
            views: HashMap::new(),
            screens: HashMap::new(),
            sent_screens: HashMap::new(),
            client_mobs: HashMap::new(),
            stats: MapStats::default(),
            trace: std::env::var("BWORLD_MAP_TRACE").is_ok_and(|v| v == "1"),
            published_at: f32::NEG_INFINITY,
            last_publish: None,
            view_src: HashMap::new(),
        }
    }

    /// The id of `appearance` in the world's table (added the first time).
    pub fn intern(&mut self, mut appearance: RuntimeAppearance) -> u32 {
        appearance.id = 0;
        if let Some(id) = self.index.get(&appearance) {
            return *id;
        }
        let id = self.table.push(appearance.clone());
        self.index.insert(appearance, id);
        id
    }

    /// The published row of `o`, when it is on the map.
    pub fn row(&self, o: ObjId) -> Option<MapAtom> {
        self.rows.get(&o).copied()
    }

    fn mark(&mut self, o: ObjId) {
        let i = o.0 as usize;
        if i >= self.marked.len() {
            self.marked.resize(i + 1, false);
        }
        if !self.marked[i] {
            self.marked[i] = true;
            self.dirty.push(o);
        }
    }

    fn place_row(&mut self, o: ObjId, row: Option<MapAtom>) {
        let old = match row {
            Some(r) => self.rows.insert(o, r),
            None => self.rows.remove(&o),
        };
        if old == row {
            return;
        }
        let dims = self.dims;
        let old_chunk = old.map(|r| MapSnapshot::chunk_of(dims, r.pos));
        let new_chunk = row.map(|r| MapSnapshot::chunk_of(dims, r.pos));
        if old_chunk != new_chunk {
            if let Some(c) = old_chunk {
                if let Some(at) = self.members[c].iter().position(|x| *x == o) {
                    self.members[c].swap_remove(at);
                }
            }
            if let Some(c) = new_chunk {
                self.members[c].push(o);
            }
        }
        for c in [old_chunk, new_chunk].into_iter().flatten() {
            self.stale[c] = true;
        }
    }
}

impl World {
    /// A slot of `o` was written (`set_slot`): mark it when the slot is an appearance variable of an atom on the map.
    pub(crate) fn map_note_slot(&mut self, o: ObjId, slot: usize) {
        let obj = &self.objects[o.0 as usize];
        let Some(ty) = obj.ty else { return };
        let on_map = obj.pos[2] != 0 || obj.loc.is_some_and(|l| self.objects[l.0 as usize].pos[2] != 0);
        if !on_map {
            return;
        }
        let Some(m) = self.map.as_mut() else { return };
        let hit = match m.masks.get(&ty) {
            Some(mask) => mask.get(slot).copied().unwrap_or(false),
            None => {
                let info = self.types.info(ty);
                let mask: Box<[bool]> =
                    info.layout.iter().map(|&i| info.vars.get(i as usize).is_some_and(|e| m.names.contains(&e.0))).collect();
                let hit = mask.get(slot).copied().unwrap_or(false);
                m.masks.insert(ty, mask);
                hit
            }
        };
        if hit {
            m.mark(o);
        }
    }

    /// `o` moved, left the world or its turf was replaced.
    pub(crate) fn map_note(&mut self, o: ObjId) {
        if let Some(m) = self.map.as_mut() {
            m.mark(o);
        }
    }

    /// Start (or restart) the map stream for a login: the table persists, the rows are built again from the map.
    pub(crate) fn map_go_live(&mut self) {
        if self.map.is_none() {
            let m = MapNet::new(self);
            self.map = Some(Box::new(m));
        }
        if !self.map_live {
            if let Some(m) = self.map.as_mut() {
                m.reset = true;
            }
            self.map_live = true;
        }
    }

    /// No client is left: stop marking.
    pub(crate) fn map_stop(&mut self) {
        self.map_live = false;
        if let Some(m) = self.map.as_mut() {
            m.views.clear();
            m.view_src.clear();
            m.client_mobs.clear();
            m.dirty.clear();
            m.marked.clear();
        }
    }

    /// Intern an appearance in the world's table (the map must be live).
    pub(crate) fn map_intern(&mut self, appearance: RuntimeAppearance) -> u32 {
        self.map_go_live();
        self.map.as_mut().expect("live").intern(appearance)
    }

    /// The appearance table's record of `id`.
    pub(crate) fn map_appearance(&self, id: u32) -> Option<Arc<RuntimeAppearance>> {
        self.map.as_ref()?.table.get(id)
    }

    /// The row of movable `o`: on a turf, its cell, dir and appearance; `None` when it is not on the map.
    fn map_row(&mut self, o: ObjId) -> Option<MapAtom> {
        let obj = self.objects.get(o.0 as usize)?;
        if obj.deleted || obj.freed || obj.pos[2] != 0 || obj.ty.is_none() {
            return None;
        }
        let l = obj.loc?;
        let lp = self.objects[l.0 as usize].pos;
        if lp[2] == 0 || !self.is_type(o, self.roots.movable) {
            return None;
        }
        let mob = self.is_type(o, self.roots.mob);
        let mut a = self.atom_appearance(o, RuntimeAppearanceKind::Movable);
        let dir = a.direction.clamp(0, 255) as u8;
        if let Some(c) = self.map.as_ref().and_then(|m| m.client_mobs.get(&o).copied()) {
            a.client = true;
            a.verbs = self.client_verbs(c);
        }
        let appearance = self.map.as_mut()?.intern(a);
        Some(MapAtom { key: o.0, mob, pos: [lp[0] - 1, lp[1] - 1, lp[2] - 1], dir, appearance })
    }

    fn map_rebuild_all(&mut self) {
        let dims = self.dims;
        let cells = usize::from(dims[0]) * usize::from(dims[1]) * usize::from(dims[2]);
        let chunks = MapSnapshot::chunks_x(dims) * MapSnapshot::chunks_y(dims) * usize::from(dims[2]);
        {
            let m = self.map.as_mut().expect("live");
            m.dims = dims;
            m.rows.clear();
            m.members = vec![Vec::new(); chunks];
            m.stale = vec![true; chunks];
            m.chunks = vec![Arc::from(Vec::new()); chunks];
            m.dirty.clear();
            m.marked.clear();
        }
        let mut turfs = vec![0u32; cells];
        for (i, t) in self.cells.clone().into_iter().enumerate() {
            if let Some(t) = t {
                let a = self.atom_appearance(t, RuntimeAppearanceKind::Turf);
                turfs[i] = self.map.as_mut().expect("live").intern(a);
            }
        }
        for i in 0..self.objects.len() {
            let o = ObjId(i as u32);
            let row = self.map_row(o);
            if row.is_some() {
                self.map.as_mut().expect("live").place_row(o, row);
            }
        }
        let m = self.map.as_mut().expect("live");
        m.turfs = Arc::from(turfs);
        m.turfs_changed = true;
        m.reset = false;
    }

    /// The verbs a client has (its mob's, then its own; a proc once), as verb indices (proc indices).
    pub(crate) fn client_verbs(&mut self, c: ObjId) -> Vec<u16> {
        let mob = match crate::client::var(self, c, b"mob") {
            Value::Obj(m) if !self.obj(m).deleted => Some(m),
            _ => None,
        };
        let mut out = Vec::new();
        for holder in mob.into_iter().chain(std::iter::once(c)) {
            if let Value::List(l) = crate::client::var(self, holder, b"verbs") {
                for item in self.lists.get(l).map(|x| x.items.clone()).unwrap_or_default() {
                    if let Value::Proc(p) = item {
                        let def = &self.image.procs[p.index()];
                        if !def.params.is_empty() {
                            continue;
                        }
                        if let Ok(i) = u16::try_from(p.index()) {
                            if !out.contains(&i) {
                                out.push(i);
                            }
                        }
                    }
                }
            }
        }
        out
    }

    /// How client `c` looks at the map now, and its mob and eye.
    fn map_view(&mut self, c: ObjId) -> (ClientView, (Option<ObjId>, Option<ObjId>)) {
        use crate::client::var;
        let mob = match var(self, c, b"mob") {
            Value::Obj(m) if !self.obj(m).deleted => Some(m),
            _ => None,
        };
        let eye = match var(self, c, b"eye") {
            Value::Obj(e) if !self.obj(e).deleted => Some(e),
            _ => mob,
        };
        let radius = match var(self, c, b"view") {
            Value::Null => crate::client::view_radius(&var(self, crate::world::WORLD_OBJ, b"view")),
            v => crate::client::view_radius(&v),
        };
        let eye_cell = eye.and_then(|e| self.coords(e)).map(|p| [p[0] - 1, p[1] - 1, p[2] - 1]);
        let eye_flags = eye
            .and_then(|e| self.map.as_ref()?.rows.get(&e).copied())
            .and_then(|r| self.map_appearance(r.appearance))
            .map_or(0, |a| a.flag_word());
        let view = ClientView {
            mob: mob.filter(|m| self.map.as_ref().is_some_and(|x| x.rows.contains_key(m))).map(|m| m.0),
            eye: eye_cell,
            radius,
            eye_flags,
        };
        (view, (mob, eye))
    }

    /// Client `c`'s screen objects (`client.screen`, objs and mobs in list order, each once) as frame rows: position 0xffff,
    /// the appearance with its `screen_loc`.
    fn map_screen(&mut self, c: ObjId) -> Arc<[MapAtom]> {
        let Value::List(l) = crate::client::var(self, c, b"screen") else { return Arc::from(Vec::new()) };
        let items = self.lists.get(l).map(|x| x.items.clone()).unwrap_or_default();
        let mut out: Vec<MapAtom> = Vec::new();
        for item in items {
            let Value::Obj(o) = item else { continue };
            if self.obj(o).deleted || !self.is_type(o, self.roots.movable) || out.iter().any(|a| a.key == o.0) {
                continue;
            }
            let mut a = self.atom_appearance(o, RuntimeAppearanceKind::Movable);
            a.screen_loc = match crate::client::var(self, o, b"screen_loc") {
                Value::Str(s) => Some(String::from_utf8_lossy(&s).into_owned()),
                _ => Some(String::new()),
            };
            let dir = a.direction.clamp(0, 255) as u8;
            let Some(m) = self.map.as_mut() else { break };
            let appearance = m.intern(a);
            out.push(MapAtom { key: o.0, mob: false, pos: [0xffff; 3], dir, appearance });
        }
        if self.net.as_ref().is_some_and(|n| n.trace) && !out.is_empty() {
            eprintln!("[net] screen of {c:?}: {:?}", out.iter().map(|a| (a.key, a.appearance)).collect::<Vec<_>>());
        }
        Arc::from(out)
    }

    /// When marks are waiting for the next publish ([`MAP_PUBLISH_INTERVAL`]): the world thread wakes then.
    pub(crate) fn map_publish_due(&self) -> Option<Instant> {
        let m = self.map.as_ref().filter(|_| self.map_live)?;
        if m.dirty.is_empty() {
            return None;
        }
        Some(m.last_publish.map_or_else(Instant::now, |t| t + MAP_PUBLISH_INTERVAL))
    }

    /// Turn what was marked into rows, rebuild the chunks it touched, and feed every client a frame when its map or view
    /// changed. Returns the frame of the client `only` asked for (the login's), built even when nothing changed.
    pub(crate) fn map_publish(&mut self, only: Option<ObjId>) -> Option<MapFrame> {
        if !self.map_live {
            return None;
        }
        let time = self.time;
        let started = Instant::now();
        let new_tick = self.map.as_ref().is_some_and(|m| m.published_at != time || m.reset || m.dims != self.dims);
        if only.is_none() && !new_tick {
            let m = self.map.as_ref().expect("live");
            if m.dirty.is_empty() || m.last_publish.is_some_and(|t| started.duration_since(t) < MAP_PUBLISH_INTERVAL) {
                return None;
            }
        }
        if let Some(m) = self.map.as_mut() {
            m.published_at = time;
            m.last_publish = Some(started);
        }
        if self.map.as_ref().is_some_and(|m| m.reset || m.dims != self.dims) {
            self.map_rebuild_all();
        }
        // Client mobs (read once per tick and at a login): a mob that gained or lost its client is drawn again.
        let mut playing = HashMap::new();
        if new_tick || only.is_some() {
            for i in 0..self.clients.conns.len() {
                let c = self.clients.conns[i].obj;
                if let Value::Obj(m) = crate::client::var(self, c, b"mob") {
                    playing.insert(m, c);
                }
            }
        } else {
            playing = self.map.as_ref().expect("live").client_mobs.clone();
        }
        {
            let m = self.map.as_mut().expect("live");
            if m.client_mobs != playing {
                let changed: Vec<ObjId> = m
                    .client_mobs
                    .keys()
                    .chain(playing.keys())
                    .filter(|o| m.client_mobs.get(o) != playing.get(o))
                    .copied()
                    .collect();
                m.client_mobs = playing;
                for o in changed {
                    m.mark(o);
                }
            }
        }
        let dirty = std::mem::take(&mut self.map.as_mut().expect("live").dirty);
        let rows_built = dirty.len();
        let marked: HashSet<ObjId> = if new_tick { HashSet::new() } else { dirty.iter().copied().collect() };
        for &o in &dirty {
            if let Some(m) = self.map.as_mut() {
                if let Some(b) = m.marked.get_mut(o.0 as usize) {
                    *b = false;
                }
            }
            let Some(obj) = self.objects.get(o.0 as usize) else { continue };
            if obj.pos[2] != 0 && !obj.deleted {
                let p = obj.pos;
                let a = self.atom_appearance(o, RuntimeAppearanceKind::Turf);
                let m = self.map.as_mut().expect("live");
                let id = m.intern(a);
                let cell = usize::from(p[0] - 1)
                    + usize::from(p[1] - 1) * usize::from(m.dims[0])
                    + usize::from(p[2] - 1) * usize::from(m.dims[0]) * usize::from(m.dims[1]);
                if m.turfs.get(cell).is_some_and(|x| *x != id) {
                    let mut t = m.turfs.to_vec();
                    t[cell] = id;
                    m.turfs = Arc::from(t);
                    m.turfs_changed = true;
                }
                continue;
            }
            let row = self.map_row(o);
            self.map.as_mut().expect("live").place_row(o, row);
        }
        let m = self.map.as_mut().expect("live");
        let mut rebuilt = 0;
        for c in 0..m.stale.len() {
            if m.stale[c] {
                m.stale[c] = false;
                let atoms: Vec<MapAtom> = m.members[c].iter().filter_map(|o| m.rows.get(o).copied()).collect();
                m.chunks[c] = Arc::from(atoms);
                rebuilt += 1;
            }
        }
        let changed = rebuilt > 0 || m.turfs_changed || m.snapshot.is_none();
        if changed {
            m.seq += 1;
            m.snapshot = Some(Arc::new(MapSnapshot {
                seq: m.seq,
                dims: m.dims,
                chunks: m.chunks.clone(),
                turfs: m.turfs.clone(),
                appearances: m.table.clone(),
            }));
            m.turfs_changed = false;
        }
        let snapshot = m.snapshot.clone().expect("built");
        let mut fed = 0;
        let mut answer = None;
        for i in 0..self.clients.conns.len() {
            let c = self.clients.conns[i].obj;
            // The view is read again at each tick, at a login, and when the client's mob or eye was marked.
            let cached = self.map.as_ref().and_then(|m| Some((m.view_src.get(&c)?, m.views.get(&c)?)));
            let view = match cached {
                Some(((mob, eye), view))
                    if !new_tick && Some(c) != only && !mob.is_some_and(|x| marked.contains(&x)) && !eye.is_some_and(|x| marked.contains(&x)) =>
                {
                    *view
                }
                _ => {
                    let (view, src) = self.map_view(c);
                    self.map.as_mut().expect("live").view_src.insert(c, src);
                    view
                }
            };
            // The screen is read at each tick and at a login (its objects' looks are not marked: they are not on the map).
            let screen = if new_tick || Some(c) == only || !self.map.as_ref().is_some_and(|m| m.screens.contains_key(&c)) {
                let s = self.map_screen(c);
                self.map.as_mut().expect("live").screens.insert(c, s.clone());
                s
            } else {
                self.map.as_ref().expect("live").screens[&c].clone()
            };
            let m = self.map.as_mut().expect("live");
            let same = m.views.get(&c) == Some(&view) && m.sent_screens.get(&c).is_some_and(|s| *s == screen);
            m.sent_screens.insert(c, screen.clone());
            if Some(c) == only {
                m.views.insert(c, view);
                answer = Some(MapFrame { snapshot: snapshot.clone(), view, screen });
                continue;
            }
            if changed || !same {
                m.views.insert(c, view);
                self.clients.conns[i].outbound.map.publish(MapFrame { snapshot: snapshot.clone(), view, screen });
                fed += 1;
            }
        }
        let m = self.map.as_mut().expect("live");
        let busy = started.elapsed();
        m.stats.publishes += 1;
        m.stats.rows_built += rows_built as u64;
        m.stats.chunks_rebuilt += rebuilt as u64;
        m.stats.frames_fed += fed;
        m.stats.busy += busy;
        if m.trace && (changed || fed > 0) {
            eprintln!(
                "[map] publish {}: {rows_built} marked, {rebuilt} chunks, {fed} clients fed, {:.3} ms",
                m.seq,
                busy.as_secs_f64() * 1000.0
            );
        }
        answer
    }
}
