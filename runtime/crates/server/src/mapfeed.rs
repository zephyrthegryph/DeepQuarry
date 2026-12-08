//! The map stream: what a client sees of the world, as DreamDaemon 516.1687 sends it.
//!
//! The world thread publishes, after each burst of work, one immutable [`MapSnapshot`] (the movable atoms on the map by
//! 16x16 chunk, the turf appearance of every cell, the shared [`AppearanceTable`]) and hands each logged-in client a
//! [`MapFrame`]: that snapshot plus the client's own [`ClientView`] (eye, view size). The frame goes into the client's
//! [`MapFeed`], a one-frame slot: a newer frame replaces one the connection has not taken yet (coalescing, counted), so a
//! slow client only ever falls behind to the newest map, never by a queue of them.
//!
//! The connection task (on the tokio workers, one per client, in parallel) owns a [`ClientMapState`]: which atoms the client
//! has, under which table slot and generation, which appearances it was described, the turf grid it holds, where its eye
//! was. [`ClientMapState::update`] diffs the newest frame against it and returns the packets, built with the protocol crate's
//! types: `0x0026` descriptions first, `0x00f1` turf changes, `0x0008` (objs) and `0x0007` (mobs, with the eye prefix) and the
//! `0x006a` turf index of the client's mob. The world thread's cost does not depend on packet bytes or client count beyond
//! one pointer per client per publish.
//!
//! Grammar sources (DreamDaemon captures `runtime/captures/headless-net-scene-516.1687/scene{1,2}.headless.txt`, the
//! receiver at `byondcore.dll` VA 0x10048890, `runtime/docs/net-threads.md` "Map stream"):
//! - Each table (mobs in `0x0007`, objs in `0x0008`) numbers atoms by slot (freed slots are reused, lowest first) and a
//!   generation per client (1 is the client's mob: it is created first). Sections: 1 removal; 2 position (0-based x, y,
//!   z); 3 link `0x0000ffff`; 4 direction (one byte); 5 appearance; 6 rectangle (zeros). Creation is 2+3+4+5+6, a move 2+3,
//!   a turn 4+5, an appearance change 5. One state byte `0x00` follows section 10.
//! - The send region is the eye's cell plus the view radius plus 2 on each side; an atom leaving it is removed.
//! - An eye move adds the prefix: `0x0007` flags 0x02/0x04 with the new eye x/y pair, the 22-byte block (eye is the mob,
//!   state 3, the eye appearance's flag word, 0, 0.0, 32.0, eye x, eye y) and, for the second and later steps on an axis, the
//!   step count before this one (0x08/0x10); `0x0008` gets header words 0x02/0x04 with the step count after it.
//! - Login: `0x0008` (flags 0x01) then `0x0007` (flags 0xe7: both pairs, the block with word 0x46-style flags, state byte
//!   0, the mob reference as an internal value, the extended view block), then `0x006a` with the mob's cell index.
//! - Turf changes are `0x00f1`: a count, then per cell its index, its appearance and a zero word.
//! - The client holds the turfs and areas of one region, not the map (`fixtures/byond-516/net_bigmap_probe.dm`, a 100x100x2
//!   world with view 7): the eye's cell plus the view radius plus 6 on each side (the `0x003e` outer span, 27 cells for view
//!   7), clamped to the map. It arrives as `0x0061` (origin and the region's turfs) and `0x0020` (its area instances, with
//!   the mappings of instances new to the client) when the eye first lands on the map or changes level; nothing while the
//!   eye is in nullspace (the game's lobby mob). When the padded view (radius plus 2) would leave it, the region is centred
//!   on the eye again: `0x0014` (the new origin and the cells new to the client, row by row) and `0x0020` (their areas).
//!   Turf changes (`0x00f1`) are sent only for cells the client holds.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use rustydream_protocol::world::{
    LifecycleHeader5161687, LifecycleMixedCodecContext, LifecycleMixedPacket, LifecycleMixedRecord,
    LifecyclePackedRectangle, LifecycleReferencePair, LifecycleSection2Coordinates, MapInternalValue,
    MapUpdateCommonBlock5161687, MapUpdateExtendedFlags, MapUpdateExtendedPayload5161687, MapUpdateHeaderFlags,
    MapUpdatePrefix5161687, MapWorldUpdate5161687, MapWorldUpdateSections5161687,
};

use rustydream_protocol::world::{AreaComposition, AreaInstanceAppearance, encode_tile_region, tile_run_operations};

use crate::{RuntimeAppearance, RuntimeWorldLayout};

/// Chunk side, in cells.
pub const CHUNK: u16 = 16;
/// Cells past the view radius the stream still carries (DreamDaemon: the npc of scene 1 appears 5 cells out with view 3).
pub const REGION_MARGIN: u16 = 2;
/// Cells past the view radius the client's turf region holds on each side (the `0x003e` outer span: view, 2 x 2 overscan,
/// 8; `net_bigmap_probe.dm`).
pub const TURF_REGION_MARGIN: u16 = 6;

/// The turfs and areas a client holds: 0-based origin (x, y, z) and size (see the module doc).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TurfRegion {
    pub origin: [u16; 3],
    pub span: [u16; 2],
}

impl TurfRegion {
    /// The region centred on `eye`, clamped to the map.
    pub fn around(eye: [u16; 3], radius: [u16; 2], dims: [u16; 3]) -> Self {
        let mut origin = [0, 0, eye[2]];
        let mut span = [0; 2];
        for axis in 0..2 {
            let reach = radius[axis].saturating_add(TURF_REGION_MARGIN);
            span[axis] = reach.saturating_mul(2).saturating_add(1).min(dims[axis]);
            origin[axis] = eye[axis].saturating_sub(reach).min(dims[axis] - span[axis]);
        }
        Self { origin, span }
    }

    pub fn contains(&self, pos: [u16; 3]) -> bool {
        pos[2] == self.origin[2]
            && (0..2).all(|a| pos[a] >= self.origin[a] && pos[a] - self.origin[a] < self.span[a])
    }

    /// Whether the padded view around `eye` (radius plus 2, within the map) lies inside the region.
    fn holds_view(&self, eye: [u16; 3], radius: [u16; 2], dims: [u16; 3]) -> bool {
        eye[2] == self.origin[2]
            && (0..2).all(|a| {
                let reach = radius[a].saturating_add(REGION_MARGIN);
                let lo = eye[a].saturating_sub(reach);
                let hi = eye[a].saturating_add(reach).min(dims[a].saturating_sub(1));
                lo >= self.origin[a] && hi < self.origin[a] + self.span[a]
            })
    }

    /// Every cell, row by row (x fastest).
    pub fn cells(&self) -> impl Iterator<Item = [u16; 3]> + '_ {
        let [x0, y0, z] = self.origin;
        (y0..y0 + self.span[1]).flat_map(move |y| (x0..x0 + self.span[0]).map(move |x| [x, y, z]))
    }
}

/// What a client's mouse reference resolved to on its connection task ([`ClientMapState::resolve_cid`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseTarget {
    None,
    /// The world key ([`MapAtom::key`]) of a movable atom the client was sent.
    Atom(u32),
    /// A turf, 0-based x, y, z.
    Turf([u16; 3]),
    /// An area instance as the client names it.
    Area(u32),
    /// A reference this client does not hold (or a kind not resolved).
    Unresolved { kind: u8, payload: u32 },
}

/// One movable atom on the map, as the snapshot holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MapAtom {
    /// The world's stable key for the atom (its object id).
    pub key: u32,
    /// A mob (table of `0x0007`), else an obj (`0x0008`).
    pub mob: bool,
    /// 0-based x, y, z.
    pub pos: [u16; 3],
    pub dir: u8,
    /// Id in the [`AppearanceTable`].
    pub appearance: u32,
}

/// The appearances every snapshot names, by id: append-only, shared by the world thread (which adds) and the connection
/// tasks (which read to describe). The lock is held only to push or to clone one `Arc`.
#[derive(Default, Debug)]
pub struct AppearanceTable {
    list: RwLock<Vec<Arc<RuntimeAppearance>>>,
}

impl AppearanceTable {
    /// Add `appearance` (its `id` is set to the new index); returns the id.
    pub fn push(&self, mut appearance: RuntimeAppearance) -> u32 {
        let mut list = self.list.write().unwrap_or_else(std::sync::PoisonError::into_inner);
        let id = list.len() as u32;
        appearance.id = id;
        list.push(Arc::new(appearance));
        id
    }

    pub fn get(&self, id: u32) -> Option<Arc<RuntimeAppearance>> {
        self.list.read().unwrap_or_else(std::sync::PoisonError::into_inner).get(id as usize).cloned()
    }

    pub fn len(&self) -> usize {
        self.list.read().unwrap_or_else(std::sync::PoisonError::into_inner).len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// The map at one point of world time. Immutable; chunks and the turf grid are shared with the snapshots before it when
/// they did not change.
#[derive(Debug)]
pub struct MapSnapshot {
    pub seq: u64,
    pub dims: [u16; 3],
    /// Atoms by chunk: index `(z * chunks_y + cy) * chunks_x + cx`.
    pub chunks: Vec<Arc<[MapAtom]>>,
    /// The turf appearance of every cell (x fastest, then y, then z).
    pub turfs: Arc<[u32]>,
    pub appearances: Arc<AppearanceTable>,
}

impl MapSnapshot {
    pub fn chunks_x(dims: [u16; 3]) -> usize {
        usize::from(dims[0].div_ceil(CHUNK))
    }

    pub fn chunks_y(dims: [u16; 3]) -> usize {
        usize::from(dims[1].div_ceil(CHUNK))
    }

    /// The chunk of 0-based cell `pos`.
    pub fn chunk_of(dims: [u16; 3], pos: [u16; 3]) -> usize {
        (usize::from(pos[2]) * Self::chunks_y(dims) + usize::from(pos[1] / CHUNK)) * Self::chunks_x(dims)
            + usize::from(pos[0] / CHUNK)
    }

    /// Every atom on level `z` within `lo..=hi` (0-based, inclusive).
    pub fn atoms_in(&self, lo: [u16; 2], hi: [u16; 2], z: u16) -> impl Iterator<Item = &MapAtom> {
        let dims = self.dims;
        let (cx0, cx1) = (lo[0] / CHUNK, hi[0] / CHUNK);
        let (cy0, cy1) = (lo[1] / CHUNK, hi[1] / CHUNK);
        (cy0..=cy1).flat_map(move |cy| (cx0..=cx1).map(move |cx| (cx, cy))).flat_map(move |(cx, cy)| {
            let i = Self::chunk_of(dims, [cx * CHUNK, cy * CHUNK, z]);
            self.chunks.get(i).map(|c| &c[..]).unwrap_or(&[]).iter().filter(move |a| {
                a.pos[2] == z && (lo[0]..=hi[0]).contains(&a.pos[0]) && (lo[1]..=hi[1]).contains(&a.pos[1])
            })
        })
    }

    /// The linear cell index of 0-based `pos` (the turf grid's, `0x006a`'s and `0x00f1`'s).
    pub fn cell_index(&self, pos: [u16; 3]) -> u32 {
        let [dx, dy, _] = self.dims;
        u32::from(pos[0]) + u32::from(pos[1]) * u32::from(dx) + u32::from(pos[2]) * u32::from(dx) * u32::from(dy)
    }
}

/// What one client looks from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClientView {
    /// The client's mob (`client.mob`), when it has one on the map.
    pub mob: Option<u32>,
    /// The eye's cell, 0-based (`client.eye`, the mob by default); `None`: the client sees nothing of the map.
    pub eye: Option<[u16; 3]>,
    /// The view radius on each axis (`client.view`, else `world.view`).
    pub radius: [u16; 2],
    /// The flag word of the eye's appearance (the block's first word: 0x46 for DreamDaemon's client mob facing south,
    /// 0x246 once it faces elsewhere).
    pub eye_flags: u32,
}

/// One client's map at one point: the snapshot and how the client looks at it.
#[derive(Clone, Debug)]
pub struct MapFrame {
    pub snapshot: Arc<MapSnapshot>,
    pub view: ClientView,
    /// The client's screen objects (`client.screen`), in list order: objs of the `0x0008` table at position 0xffff (scene 2),
    /// each named in `0x0076` by its table slot and generation.
    pub screen: Arc<[MapAtom]>,
}

/// Two frames are the same when they are the same snapshot seen the same way.
impl PartialEq for MapFrame {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.snapshot, &other.snapshot) && self.view == other.view && self.screen == other.screen
    }
}

impl Eq for MapFrame {}

/// A client's one-frame slot (see the module doc).
#[derive(Debug, Default)]
pub struct MapFeed {
    slot: Mutex<Option<MapFrame>>,
    notify: tokio::sync::Notify,
    /// Frames replaced before the connection took them.
    pub coalesced: AtomicU64,
    /// Frames published.
    pub published: AtomicU64,
}

impl MapFeed {
    pub fn publish(&self, frame: MapFrame) {
        let replaced = self.slot.lock().unwrap_or_else(std::sync::PoisonError::into_inner).replace(frame).is_some();
        self.published.fetch_add(1, Ordering::Relaxed);
        if replaced {
            self.coalesced.fetch_add(1, Ordering::Relaxed);
        }
        self.notify.notify_one();
    }

    /// The newest frame, without waiting.
    pub fn take(&self) -> Option<MapFrame> {
        self.slot.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take()
    }

    /// Wait for a frame.
    pub async fn next(&self) -> MapFrame {
        loop {
            if let Some(frame) = self.take() {
                return frame;
            }
            self.notify.notified().await;
        }
    }
}

/// An atom the client holds.
#[derive(Clone, Copy, Debug)]
struct Known {
    mob: bool,
    slot: u32,
    generation: u16,
    pos: [u16; 3],
    dir: u8,
    appearance: u32,
    /// The update that last saw it in the region.
    seen: u64,
    /// A screen object (position 0xffff, member of the client's screen, not of the region).
    screen: bool,
}

/// The packets one update produced, in sending order.
#[derive(Debug, Default)]
pub struct MapOutput {
    /// Turf appearances to describe (`0x0026`) before [`Self::turf_region`] names them.
    pub turf_region_describe: Vec<Arc<RuntimeAppearance>>,
    /// The client's turf region, first: `0x0061` (a new region) or `0x0014` (a scroll), with its payload.
    pub turf_region: Option<(u16, Vec<u8>)>,
    /// Area appearances to describe before [`Self::area_region`] maps them.
    pub area_region_describe: Vec<Arc<RuntimeAppearance>>,
    /// `0x0020` for the same cells as [`Self::turf_region`].
    pub area_region: Option<AreaComposition>,
    /// Appearances to describe (`0x0026`) before anything below names them.
    pub describe: Vec<Arc<RuntimeAppearance>>,
    /// `0x00f1` payloads.
    pub turf_changes: Vec<Vec<u8>>,
    /// `0x0076` payloads (screen additions and removals; one packet holds up to 255 bytes of records). DreamDaemon sends them
    /// before the `0x0008` that creates the objects (scene 2).
    pub screen: Vec<Vec<u8>>,
    /// `0x0008` payload.
    pub objs: Option<Vec<u8>>,
    /// `0x0007` payload.
    pub mobs: Option<Vec<u8>>,
    /// `0x0007` goes before `0x0008`: DreamDaemon sends the objs first only at login (scene capture: every eye move is
    /// `0x0007` then `0x0008`).
    pub mobs_first: bool,
    /// `0x006a`: the client mob's cell index, and whether it is the login (initial) form.
    pub mob_cell: Option<(u32, bool)>,
}

impl MapOutput {
    pub fn is_empty(&self) -> bool {
        self.turf_region.is_none()
            && self.area_region.is_none()
            && self.describe.is_empty()
            && self.turf_changes.is_empty()
            && self.screen.is_empty()
            && self.objs.is_none()
            && self.mobs.is_none()
            && self.mob_cell.is_none()
    }
}

#[derive(Default)]
struct Sections {
    s1: Vec<LifecycleMixedRecord<()>>,
    s2: Vec<LifecycleMixedRecord<LifecycleSection2Coordinates>>,
    s3: Vec<LifecycleMixedRecord<LifecycleReferencePair>>,
    s4: Vec<LifecycleMixedRecord<u8>>,
    s5: Vec<LifecycleMixedRecord<LifecycleReferencePair>>,
    s6: Vec<LifecycleMixedRecord<LifecyclePackedRectangle>>,
}

impl Sections {
    fn is_empty(&self) -> bool {
        self.s1.is_empty() && self.s2.is_empty() && self.s4.is_empty() && self.s5.is_empty()
    }

    fn record<T>(k: &Known, value: T) -> LifecycleMixedRecord<T> {
        LifecycleMixedRecord { primary: k.slot, context: Some(k.generation), value }
    }

    fn position(&mut self, k: &Known) {
        self.s2.push(Self::record(
            k,
            LifecycleSection2Coordinates::Absolute { x: k.pos[0], y: k.pos[1], scalar: Some(k.pos[2]) },
        ));
        self.s3.push(Self::record(k, LifecycleReferencePair { secondary: 0x0000_ffff }));
    }

    fn look(&mut self, k: &Known, dir: bool) {
        if dir {
            self.s4.push(Self::record(k, k.dir));
        }
        self.s5.push(Self::record(k, LifecycleReferencePair { secondary: k.appearance }));
    }

    fn create(&mut self, k: &Known) {
        self.position(k);
        self.look(k, true);
        self.s6.push(Self::record(k, LifecyclePackedRectangle { x: 0, y: 0, width: 0, height: 0 }));
    }
}

/// A connection's side of the map stream (see the module doc).
#[derive(Debug, Default)]
pub struct ClientMapState {
    known: HashMap<u32, Known>,
    /// Free slots per table (objs, mobs), and the next new slot.
    free: [Vec<u32>; 2],
    next_slot: [u32; 2],
    next_generation: u16,
    described: std::collections::HashSet<u32>,
    turfs: Option<Arc<[u32]>>,
    /// The world's area instances and their appearances (the login layout); without it no `0x0020` is sent.
    world: Option<Arc<RuntimeWorldLayout>>,
    /// The turfs and areas the client holds.
    region: Option<TurfRegion>,
    /// Area instances whose appearance the client was told (`0x0020` mappings).
    mapped_areas: std::collections::HashSet<u32>,
    eye: Option<[u16; 3]>,
    /// Eye steps on x and y so far.
    steps: [u16; 2],
    mob_cell: Option<u32>,
    updates: u64,
    /// Updates that produced packets, and frames diffed (for the trace).
    pub frames: u64,
}

impl ClientMapState {
    /// The world object a client's mouse reference names (a "Cid": kind byte, u32 payload; `runtime/docs/net-threads.md`
    /// "Mouse"). DreamDaemon 516.1687, probed with `fixtures/byond-516/mouse_target_probe.dm`: kind 1 is an atom of the
    /// obj table (`0x0008`) and kind 2 of the mob table (`0x0007`), the payload its slot; kind 3 a turf, payload
    /// `x | y << 16` (0-based, on the client's z); kind 4 an area by instance; kind 0 nothing. Kind 15 (the client's
    /// `TurfCid` for a turf on another z, payload `(z * maxy + y) * maxx + x`) did not resolve on the server.
    pub fn resolve_cid(&self, kind: u8, payload: u32) -> MouseTarget {
        match kind {
            0 => MouseTarget::None,
            1 | 2 => {
                let mob = kind == 2;
                self.known
                    .iter()
                    .find(|(_, k)| k.mob == mob && k.slot == payload)
                    .map_or(MouseTarget::Unresolved { kind, payload }, |(key, _)| MouseTarget::Atom(*key))
            }
            3 => match self.eye {
                Some(eye) => MouseTarget::Turf([(payload & 0xffff) as u16, (payload >> 16) as u16, eye[2]]),
                None => MouseTarget::Unresolved { kind, payload },
            },
            4 => MouseTarget::Area(payload),
            _ => MouseTarget::Unresolved { kind, payload },
        }
    }

    /// Whether appearance `id` was described to this client; marks it described.
    pub fn describe_once(&mut self, id: u32) -> bool {
        self.described.insert(id)
    }

    /// The world's areas (the login layout's instances and their appearances), for the `0x0020` of the client's region.
    pub fn set_world(&mut self, world: Arc<RuntimeWorldLayout>) {
        self.world = Some(world);
    }

    /// The turfs and areas the client holds.
    pub fn region(&self) -> Option<TurfRegion> {
        self.region
    }

    /// Move the client's region for an eye at `eye` (see the module doc): `0x0061` for a new region (first landing, another
    /// level, another view size, or no overlap), `0x0014` with the cells new to the client when the padded view leaves the
    /// region, each followed by the `0x0020` of the same cells.
    fn move_region(&mut self, frame: &MapFrame, eye: [u16; 3], out: &mut MapOutput) {
        let snap = &frame.snapshot;
        let radius = frame.view.radius;
        let old = self.region;
        let fresh = TurfRegion::around(eye, radius, snap.dims);
        let target = match old {
            Some(o) if o.span == fresh.span && o.holds_view(eye, radius, snap.dims) => o,
            _ => fresh,
        };
        if old == Some(target) {
            return;
        }
        let scroll = old.filter(|o| {
            o.origin[2] == target.origin[2]
                && o.span == target.span
                && (0..2).all(|a| o.origin[a].abs_diff(target.origin[a]) < o.span[a])
        });
        let cells: Vec<[u16; 3]> = match scroll {
            Some(o) => target.cells().filter(|c| !o.contains(*c)).collect(),
            None => target.cells().collect(),
        };
        self.region = Some(target);
        if cells.is_empty() {
            return;
        }
        let turfs: Vec<u32> = cells.iter().map(|c| snap.turfs.get(snap.cell_index(*c) as usize).copied().unwrap_or(0)).collect();
        let mut seen = std::collections::HashSet::new();
        for &id in &turfs {
            if seen.insert(id) && self.described.insert(id) {
                if let Some(a) = snap.appearances.get(id) {
                    out.turf_region_describe.push(a);
                }
            }
        }
        let kind = if scroll.is_some() { 0x0014 } else { 0x0061 };
        out.turf_region = Some((kind, encode_tile_region(target.origin, &turfs)));
        let Some(world) = self.world.clone() else {
            return;
        };
        let instances: Vec<u32> =
            cells.iter().map(|c| world.area_instances.get(snap.cell_index(*c) as usize).copied().unwrap_or(0)).collect();
        let mut new_mappings = BTreeMap::new();
        for &instance in &instances {
            if !self.mapped_areas.contains(&instance) {
                new_mappings.insert(instance, world.area_appearances.get(&instance).copied().unwrap_or(0));
            }
        }
        let mut mappings = Vec::with_capacity(new_mappings.len());
        for (instance_id, appearance_id) in new_mappings {
            self.mapped_areas.insert(instance_id);
            if self.described.insert(appearance_id) {
                if let Some(a) = snap.appearances.get(appearance_id) {
                    out.area_region_describe.push(a);
                }
            }
            mappings.push(AreaInstanceAppearance { instance_id, appearance_id });
        }
        out.area_region = Some(AreaComposition { instance_operations: tile_run_operations(&instances), mappings });
    }

    fn slot(&mut self, mob: bool) -> u32 {
        let t = usize::from(mob);
        // Lowest free slot first (DreamDaemon reused slot 0 for the next obj after the first was deleted).
        if let Some(at) = self.free[t].iter().enumerate().min_by_key(|(_, s)| **s).map(|(i, _)| i) {
            return self.free[t].swap_remove(at);
        }
        let s = self.next_slot[t];
        self.next_slot[t] += 1;
        s
    }

    fn generation(&mut self) -> u16 {
        self.next_generation = self.next_generation.wrapping_add(1).max(1);
        self.next_generation
    }

    fn need(&mut self, frame: &MapFrame, id: u32, out: &mut MapOutput) {
        if self.described.insert(id) {
            if let Some(a) = frame.snapshot.appearances.get(id) {
                out.describe.push(a);
            }
        }
    }

    /// Diff `frame` against what the client holds. `login`: the first update after the bootstrap (the reset forms).
    pub fn update(&mut self, frame: &MapFrame, login: bool) -> MapOutput {
        self.updates += 1;
        self.frames += 1;
        let stamp = self.updates;
        let snap = &frame.snapshot;
        let view = frame.view;
        let mut out = MapOutput::default();
        let mut sec = [Sections::default(), Sections::default()];

        // The region first (its cells carry the turfs as they are now), then the turfs the client held before and still
        // holds that changed.
        let held = self.region;
        if let Some(eye) = view.eye {
            self.move_region(frame, eye, &mut out);
        }
        if let (Some(old), Some(held), Some(now)) = (&self.turfs, held, self.region) {
            if !Arc::ptr_eq(old, &snap.turfs) && old.len() == snap.turfs.len() {
                let [dx, dy, _] = snap.dims.map(usize::from);
                let pos = |i: usize| [(i % dx) as u16, ((i / dx) % dy) as u16, (i / (dx * dy)) as u16];
                let changed: Vec<(u32, u32)> = old
                    .iter()
                    .zip(snap.turfs.iter())
                    .enumerate()
                    .filter(|(i, (a, b))| a != b && held.contains(pos(*i)) && now.contains(pos(*i)))
                    .map(|(i, (_, b))| (i as u32, *b))
                    .collect();
                for (_, a) in &changed {
                    self.need(frame, *a, &mut out);
                }
                out.turf_changes = encode_turf_changes(&changed);
            }
        }
        self.turfs = Some(snap.turfs.clone());

        // The eye.
        let moved = match (self.eye, view.eye) {
            (Some(a), Some(b)) if !login => [a[0] != b[0], a[1] != b[1]],
            _ => [false, false],
        };
        let before = self.steps;
        for axis in 0..2 {
            if moved[axis] {
                self.steps[axis] = self.steps[axis].wrapping_add(1);
            }
        }
        self.eye = view.eye;

        // The client's mob first: it takes generation 1 at login.
        let mut order: Vec<MapAtom> = Vec::new();
        if let Some(eye) = view.eye {
            let r = [view.radius[0] + REGION_MARGIN, view.radius[1] + REGION_MARGIN];
            let lo = [eye[0].saturating_sub(r[0]), eye[1].saturating_sub(r[1])];
            let hi = [
                (eye[0] + r[0]).min(snap.dims[0].saturating_sub(1)),
                (eye[1] + r[1]).min(snap.dims[1].saturating_sub(1)),
            ];
            order.extend(snap.atoms_in(lo, hi, eye[2]).copied());
            if let Some(m) = view.mob {
                if let Some(at) = order.iter().position(|a| a.key == m) {
                    let mob = order.remove(at);
                    order.insert(0, mob);
                }
            }
        }
        for a in order {
            let t = usize::from(a.mob);
            match self.known.get(&a.key).copied() {
                Some(mut k) if k.mob == a.mob => {
                    k.seen = stamp;
                    let pos = k.pos != a.pos;
                    let dir = k.dir != a.dir;
                    let look = k.appearance != a.appearance;
                    k.pos = a.pos;
                    k.dir = a.dir;
                    k.appearance = a.appearance;
                    if look {
                        self.need(frame, a.appearance, &mut out);
                    }
                    if pos {
                        sec[t].position(&k);
                    }
                    if dir || look {
                        sec[t].look(&k, dir);
                    }
                    self.known.insert(a.key, k);
                }
                other => {
                    if let Some(k) = other {
                        // The key now names an atom of the other table: the old one goes.
                        sec[usize::from(k.mob)].s1.push(Sections::record(&k, ()));
                        self.free[usize::from(k.mob)].push(k.slot);
                    }
                    self.need(frame, a.appearance, &mut out);
                    let k = Known {
                        mob: a.mob,
                        slot: self.slot(a.mob),
                        generation: self.generation(),
                        pos: a.pos,
                        dir: a.dir,
                        appearance: a.appearance,
                        seen: stamp,
                        screen: false,
                    };
                    sec[t].create(&k);
                    self.known.insert(a.key, k);
                }
            }
        }
        // The screen: objects of the obj table at 0xffff, added and removed in `0x0076` as well.
        let mut screen_records: Vec<Vec<u8>> = Vec::new();
        for a in frame.screen.iter() {
            match self.known.get(&a.key).copied() {
                Some(mut k) if k.screen => {
                    k.seen = stamp;
                    let dir = k.dir != a.dir;
                    let look = k.appearance != a.appearance;
                    k.dir = a.dir;
                    k.appearance = a.appearance;
                    if look {
                        self.need(frame, a.appearance, &mut out);
                    }
                    if dir || look {
                        sec[0].look(&k, dir);
                    }
                    self.known.insert(a.key, k);
                }
                other => {
                    if let Some(k) = other {
                        // On the map before: it leaves the map for the screen.
                        sec[usize::from(k.mob)].s1.push(Sections::record(&k, ()));
                        self.free[usize::from(k.mob)].push(k.slot);
                    }
                    self.need(frame, a.appearance, &mut out);
                    let k = Known {
                        mob: false,
                        slot: self.slot(false),
                        generation: self.generation(),
                        pos: [0xffff; 3],
                        dir: a.dir,
                        appearance: a.appearance,
                        seen: stamp,
                        screen: true,
                    };
                    sec[0].create(&k);
                    // Control word 2 (big-endian), the obj table slot (u32), the generation (u16), the appearance (scene 2:
                    // slot 3, generation 6, matching its `0x0008` creation).
                    let mut add = 0x0002_u16.to_be_bytes().to_vec();
                    add.extend_from_slice(&k.slot.to_le_bytes());
                    add.extend_from_slice(&k.generation.to_le_bytes());
                    add.extend_from_slice(&a.appearance.to_le_bytes());
                    screen_records.push([&[2u8][..], &add].concat());
                    self.known.insert(a.key, k);
                }
            }
        }
        // What left the region (or the world), or the screen.
        let gone: Vec<u32> = self.known.iter().filter(|(_, k)| k.seen != stamp).map(|(key, _)| *key).collect();
        for key in gone {
            if let Some(k) = self.known.remove(&key) {
                if k.screen {
                    let mut rm = k.slot.to_le_bytes().to_vec();
                    rm.extend_from_slice(&rustydream_protocol::world::PINNED_SCREEN_REMOVAL_TRAILER_516_1687);
                    screen_records.push([&[1u8][..], &rm].concat());
                }
                sec[usize::from(k.mob)].s1.push(Sections::record(&k, ()));
                self.free[usize::from(k.mob)].push(k.slot);
            }
        }
        out.screen = pack_screen_records(&screen_records);

        let eye_moved = moved[0] || moved[1];
        out.mobs_first = !login;
        let [objs, mobs] = sec;
        if login || eye_moved || !objs.is_empty() {
            let mut flags = 0x01;
            let mut w2 = None;
            let mut w4 = None;
            if moved[0] {
                flags |= 0x02;
                w2 = Some(self.steps[0]);
            }
            if moved[1] {
                flags |= 0x04;
                w4 = Some(self.steps[1]);
            }
            let packet = LifecycleMixedPacket {
                header: LifecycleHeader5161687 { raw_flags: flags, optional_word_02: w2, optional_word_04: w4 },
                section_1: objs.s1,
                section_2: objs.s2,
                section_3: objs.s3,
                section_4: objs.s4,
                section_5: objs.s5,
                section_6: objs.s6,
                section_7: Vec::new(),
                section_8: Vec::new(),
                section_9: Vec::new(),
                section_10: None,
                trailing_state: Some(0),
            };
            out.objs = rustydream_protocol::world::encode_lifecycle_mixed_packet(
                &packet,
                LifecycleMixedCodecContext::PINNED_516_1687,
            )
            .ok();
        }
        if login || eye_moved || !mobs.is_empty() {
            let eye = view.eye.unwrap_or([0; 3]);
            let mut flags = 0x01_u8;
            let mut primary_pair = None;
            let mut secondary_pair = None;
            let mut skipped_a = None;
            let mut skipped_b = None;
            if login || moved[0] {
                flags |= 0x02;
                primary_pair = Some([eye[0], eye[0]]);
                if !login && before[0] > 0 {
                    flags |= 0x08;
                    skipped_a = Some(before[0].to_le_bytes());
                }
            }
            if login || moved[1] {
                flags |= 0x04;
                secondary_pair = Some([eye[1], eye[1]]);
                if !login && before[1] > 0 {
                    flags |= 0x10;
                    skipped_b = Some(before[1].to_le_bytes());
                }
            }
            let common = (flags & 0x06 != 0).then_some(MapUpdateCommonBlock5161687 {
                eye_is_mob: 1,
                eye: None,
                state_byte: fit_state(snap.dims, view.radius),
                words: [view.eye_flags, 0],
                scalars: [0.0_f32.to_bits(), 32.0_f32.to_bits()],
                position: [eye[0], eye[1]],
            });
            let (client_state_byte, global_value, extended) = if login {
                flags |= 0xe0;
                let mob_ref = view
                    .mob
                    .and_then(|m| self.known.get(&m))
                    .map(|k| (k.slot, u32::from(k.generation)))
                    .unwrap_or((0, 1));
                (
                    Some(0),
                    Some(MapInternalValue::Tag4 { first: mob_ref.0, second: mob_ref.1 }),
                    Some(MapUpdateExtendedPayload5161687 {
                        flags: MapUpdateExtendedFlags::new(0x73),
                        client_byte_221: Some(2),
                        client_byte_222: Some(0),
                        client_word_21c: None,
                        primary_view_quad: None,
                        view_origin_pair: Some([0, 0]),
                        view_delta_quad: Some([0, 0, 0, 0]),
                        pixel_bounds_quad: Some([0, 0, scroll_bound(snap.dims[0], view.radius[0]), scroll_bound(snap.dims[1], view.radius[1])]),
                    }),
                )
            } else {
                (None, None, None)
            };
            let update = MapWorldUpdate5161687 {
                prefix: MapUpdatePrefix5161687 {
                    flags: MapUpdateHeaderFlags::new(flags),
                    primary_pair,
                    secondary_pair,
                    common,
                    skipped_a,
                    skipped_b,
                    client_state_byte,
                    global_value,
                    extended,
                },
                sections: MapWorldUpdateSections5161687 {
                    section_1: mobs.s1,
                    section_2: mobs.s2,
                    section_3: mobs.s3,
                    section_4: mobs.s4,
                    section_5: mobs.s5,
                    section_6: mobs.s6,
                    section_7: Vec::new(),
                    section_8: Vec::new(),
                    section_9: Vec::new(),
                    section_10: Vec::new(),
                    trailing_state: Some(0),
                    ignored_padding: Vec::new(),
                },
            };
            out.mobs = rustydream_protocol::world::encode_map_world_update_516_1687(
                &update,
                rustydream_protocol::world::MapInternalValueCodecContext {
                    reference_width: rustydream_protocol::world::LifecycleReferenceWidth::ExtendedU32,
                    maximum_depth: 32,
                    maximum_list_count: 65535,
                },
            )
            .ok();
        }
        // The client mob's cell (`0x006a`): at login, then whenever it changes.
        let cell = view.mob.and_then(|m| self.known.get(&m)).map(|k| snap.cell_index(k.pos));
        if let Some(cell) = cell {
            if login || self.mob_cell != Some(cell) {
                out.mob_cell = Some((cell, login));
            }
        }
        self.mob_cell = cell;
        out
    }
}

/// The block's state byte, per axis: 0x01 (x) / 0x02 (y) when the map is wider than the view on that axis, 0x10 / 0x20 when
/// the view holds it whole. Fitted to two captures only: a 20x20 world with view 3 sends 0x03 (scene captures), a 3x3
/// world with view 5 sends 0x30 (`official-516.1687-login.json`).
fn fit_state(dims: [u16; 3], radius: [u16; 2]) -> u8 {
    let mut state = 0;
    for axis in 0..2 {
        state |= if dims[axis] > 2 * radius[axis] + 1 { 0x01 } else { 0x10 } << axis;
    }
    state
}

/// The last two words of the login's extended view block, per axis: the last cell (`maxx - 1`) when the map is wider than
/// the view, else `0xffff` (the same two captures as [`fit_state`]: 19 for the 20x20 world, `0xffff` for the 3x3 one).
fn scroll_bound(size: u16, radius: u16) -> u16 {
    if size > 2 * radius + 1 { size - 1 } else { 0xffff }
}

/// `0x00f1`: a count, then per cell its index, its appearance and a zero word (one packet per 4096 cells).
pub fn encode_turf_changes(changes: &[(u32, u32)]) -> Vec<Vec<u8>> {
    changes
        .chunks(4096)
        .map(|chunk| {
            let mut out = Vec::with_capacity(2 + chunk.len() * 12);
            out.extend_from_slice(&(chunk.len() as u16).to_le_bytes());
            for (cell, appearance) in chunk {
                out.extend_from_slice(&cell.to_le_bytes());
                out.extend_from_slice(&appearance.to_le_bytes());
                out.extend_from_slice(&0u32.to_le_bytes());
            }
            out
        })
        .collect()
}

/// `0x0076` packets from screen records (operation byte then data): each record is `operation, end offset, data`, and a packet
/// holds records up to the 255-byte end offset.
fn pack_screen_records(records: &[Vec<u8>]) -> Vec<Vec<u8>> {
    let mut packets: Vec<Vec<u8>> = Vec::new();
    let mut cur: Vec<u8> = Vec::new();
    for r in records {
        let len = r.len() + 1;
        if cur.len() + len > usize::from(u8::MAX) {
            packets.push(std::mem::take(&mut cur));
        }
        cur.push(r[0]);
        cur.push((cur.len() + len - 1) as u8);
        cur.extend_from_slice(&r[1..]);
    }
    if !cur.is_empty() {
        packets.push(cur);
    }
    packets
}
