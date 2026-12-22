//! Binds for `vg-power` (`rust_architecture.md` §6, §8.5): topology only.
//! Every field read/write DM does on a `Producer`/`Apc`/`Smes`/
//! `SmesInputTerminal` row (or `Smes`/`Apc`/`Producer` directly) goes through the generic
//! `vg_component_*` binds in [`crate::world`] -- there is no
//! `PowerHost`, no key table, no hand-encoded event stream. What remains
//! here is what only power's own topology (a cable's shape, a machine
//! node's cell) can't express generically: binding a
//! [`vg_power::kind::Cables`] node, and reading a region's ledger (region
//! payloads are network state, not a component, so
//! [`crate::world::component_get`] can't reach them).
//!
//! DM still names a turf by `(x, y, z)`; [`pos`] packs it into the
//! `CellId` `Cables` uses, and a cable's reach (the cells its directions
//! lead to, following DM's explicit z links) is computed here at bind.

use crate::held::HeldRead;
use vg_host::prelude::*;
use eyre::{Result, bail, eyre};
use vg_core::grid::Dir;
use vg_core::network::RegionId;
use vg_core::slot::RawHandle;
use vg_power::kind::{Cables, PowerNode};
use vg_power::{Cable, PowerLedger};

use crate::arg::{num, whole};
use crate::entity;
use crate::world::{list, with_world};

/// Node kinds in the graph (an opaque tag `NetworkHost` stores per node;
/// power does not read it back, only DM's own bookkeeping might).
/// @dm-define POWER_NODE_CABLE
pub const NODE_CABLE: u16 = 0;
/// @dm-define POWER_NODE_MACHINE
pub const NODE_MACHINE: u16 = 1;

const XY_BITS: u32 = 10;
const XY_MASK: u32 = (1 << XY_BITS) - 1;

/// A turf, packed `z << 20 | y << 10 | x` (x, y below 1024): the one
/// packing, shared with the dock's power edits (`vg_power::dock`).
const fn pos(x: u32, y: u32, z: u32) -> u32 {
    vg_power::dock::pack(x, y, z)
}

/// Where a cable's `UP` and `DOWN` lead, as DM's `GetAbove`/`GetBelow`
/// report them: the z-levels above and below (0: none) and the planar shift
/// of the cell there (a deck whose origin is not the one below it,
/// `doc/rewrite/proposals/continuous_space.md` step 4; 0, 0 for the usual
/// deck).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Vertical {
    up: u32,
    down: u32,
    up_shift: (i32, i32),
    down_shift: (i32, i32),
}

impl Vertical {
    /// No vertical reach (a planar step).
    const NONE: Self = Self { up: 0, down: 0, up_shift: (0, 0), down_shift: (0, 0) };

    /// Unshifted links to `up` and `down`.
    const fn levels(up: u32, down: u32) -> Self {
        Self { up, down, up_shift: (0, 0), down_shift: (0, 0) }
    }
}

/// `get_zstep(p, dir)`, following `v` for `UP`/`DOWN`.
fn step(p: u32, dir: u8, v: Vertical) -> Option<u32> {
    let d = Dir(dir);
    let (x, y, mut z) = (
        i64::from(p & XY_MASK),
        i64::from((p >> XY_BITS) & XY_MASK),
        p >> (2 * XY_BITS),
    );
    let mut x = x + i64::from(d.contains(vg_core::grid::Face::East))
        - i64::from(d.contains(vg_core::grid::Face::West));
    let mut y = y + i64::from(d.contains(vg_core::grid::Face::North))
        - i64::from(d.contains(vg_core::grid::Face::South));
    for (face, to, shift) in [
        (vg_core::grid::Face::Up, v.up, v.up_shift),
        (vg_core::grid::Face::Down, v.down, v.down_shift),
    ] {
        if d.contains(face) {
            if to == 0 {
                return None;
            }
            z = to;
            x += i64::from(shift.0);
            y += i64::from(shift.1);
        }
    }
    let max = i64::from(XY_MASK);
    if !(1..=max).contains(&x) || !(1..=max).contains(&y) || z == 0 {
        return None;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Some(pos(x as u32, y as u32, z))
}

/// The cells a cable at `p` reaches, each with the direction a cable there
/// must have to connect back (a diagonal also reaches its two orthogonal
/// neighbours on the same level).
fn reach(p: u32, d1: u8, d2: u8, v: Vertical) -> Vec<(u32, u8)> {
    let mut out = Vec::with_capacity(4);
    for dir in [d1, d2].into_iter().filter(|&d| d != 0) {
        if let Some(t) = step(p, dir, v) {
            out.push((t, Dir(dir).reverse().0));
        }
        if Dir(dir).is_diagonal() {
            for pair in [Dir::NORTH.union(Dir::SOUTH), Dir::EAST.union(Dir::WEST)] {
                if let Some(t) = step(p, dir & pair.0, Vertical::NONE) {
                    out.push((t, dir ^ pair.0));
                }
            }
        }
    }
    out
}

fn cell(x: &HostValue, y: &HostValue, z: &HostValue) -> Result<u32> {
    let (x, y, z) = (whole(x, "x")?, whole(y, "y")?, whole(z, "z")?);
    // A coordinate past its field would alias another turf, not fail.
    if x > XY_MASK || y > XY_MASK || z >= 1 << (32 - 2 * XY_BITS) {
        bail!("power cell ({x}, {y}, {z}) does not fit the packed turf key (x, y <= {XY_MASK})");
    }
    Ok(pos(x, y, z))
}

/// Values in a cable shape without shifts, and with them.
const SHAPE_PLAIN: usize = 8;
const SHAPE_SHIFTED: usize = 12;

/// One cable shape (`[x, y, z, d1, d2, up, down, link]`, or that followed by
/// `up dx, up dy, down dx, down dy` when a vertical link shifts its cells)
/// as the cell it is on and its [`Cable`].
fn cable_of(shape: &[HostValue]) -> Result<(u32, Cable)> {
    let (x, y, z, d1, d2, up, down, link, shifts) = match shape {
        [x, y, z, d1, d2, up, down, link] => (x, y, z, d1, d2, up, down, link, None),
        [x, y, z, d1, d2, up, down, link, udx, udy, ddx, ddy] => (x, y, z, d1, d2, up, down, link, Some([udx, udy, ddx, ddy])),
        _ => {
            bail!("shape must be [x, y, z, d1, d2, up, down, link] or that and [up dx, up dy, down dx, down dy]")
        }
    };
    let p = cell(x, y, z)?;
    let (d1, d2) = (whole(d1, "d1")? as u8, whole(d2, "d2")? as u8);
    let mut v = Vertical::levels(whole(up, "up")?, whole(down, "down")?);
    if let Some([udx, udy, ddx, ddy]) = shifts {
        v.up_shift = (crate::arg::signed(udx, "up dx")?, crate::arg::signed(udy, "up dy")?);
        v.down_shift = (crate::arg::signed(ddx, "down dx")?, crate::arg::signed(ddy, "down dy")?);
    }
    Ok((p, Cable { d1, d2, link: whole(link, "link")?, reach: reach(p, d1, d2, v) }))
}

/// Binds (or rebinds) `entity`'s node as a cable piece: `shape` is
/// `[x, y, z, d1, d2, up, down, link]`, followed by `up dx, up dy, down dx,
/// down dy` when a vertical link shifts its cells (a deck whose origin is not
/// the one below it). `entity` `0`: mints a new one (a cable has no component
/// of its own). Returns the entity handle.
/// @dm-health returns num
/// @dm-signature (entity: num, shape: list(num)) -> num
#[auxmacros::bind("/proc/vg_power_bind_cable")]
fn power_bind_cable(entity: HostValue, shape: HostValue) -> Result<HostValue> {
    let v = shape.held_list()?;
    let (p, data) = cable_of(&v)?;
    let e = entity::bind_or_reuse(num(&entity)?)?;
    bind_cable_node(e, p, data)?;
    Ok(HostValue::from(entity::entity_value(e)))
}

/// [`power_bind_cable`] after its arguments are read: binds `e`'s cable node at `p` and
/// re-evaluates any docked link on its old or new cell.
fn bind_cable_node(e: vg_core::entity::EntityId, p: u32, data: Cable) -> Result<()> {
    with_world(|w| {
        let old = old_cells(w, &[e]);
        w.edit_network::<Cables>(move |host| {
            let _ = host.bind_node(e, p, NODE_CABLE, PowerNode::Cable(data));
        })
        .map_err(|err| eyre!("{err}"))?;
        // A cable end built, rotated or replaced on a docked face is matched again now.
        crate::world::redock_power(w, &[old, vec![p]].concat(), "cable bound");
        Ok(())
    })
}

/// The cells `entities` have a power node on now (before a rebind or an unbind moves them):
/// the old ends of a docked face a re-evaluation must look at too.
fn old_cells(w: &vg_core::world::World, entities: &[vg_core::entity::EntityId]) -> Vec<u32> {
    w.network::<Cables>().map_or_else(
        |_| Vec::new(),
        |host| entities.iter().filter_map(|&e| host.node_site(e).map(|s| s.0)).collect(),
    )
}

/// A map-load chunk's cables in one call (`doc/rewrite/init_and_turfs.md`
/// §3.3 step 4): [`power_bind_cable`] for each piece, in one topology edit.
/// `entities` holds each piece's current handle (`0`: mint one) and `shapes`
/// its `x, y, z, d1, d2, up, down, link`, flattened, 8 values a piece; or 12
/// a piece, each followed by `up dx, up dy, down dx, down dy` (a batch with a
/// shifted vertical link sends every piece so). Returns the handles in order.
/// @dm-signature (entities: list(num), shapes: list(num)) -> list
#[auxmacros::bind("/proc/vg_power_bind_cable_list")]
fn power_bind_cable_list(entities: HostValue, shapes: HostValue) -> Result<HostValue> {
    let entities = entities.held_list()?;
    let shapes = shapes.held_list()?;
    let stride = if shapes.len() == entities.len() * SHAPE_PLAIN {
        SHAPE_PLAIN
    } else if shapes.len() == entities.len() * SHAPE_SHIFTED {
        SHAPE_SHIFTED
    } else {
        bail!("shapes must hold {SHAPE_PLAIN} or {SHAPE_SHIFTED} values per entity");
    };
    let mut nodes = Vec::with_capacity(entities.len());
    let mut handles = Vec::with_capacity(entities.len());
    for (entity, shape) in entities.iter().zip(shapes.chunks_exact(stride)) {
        let (p, data) = cable_of(shape)?;
        let e = entity::bind_or_reuse(num(entity)?)?;
        nodes.push((e, p, data));
        handles.push(HostValue::from(entity::entity_value(e)));
    }
    with_world(|w| {
        let ids: Vec<_> = nodes.iter().map(|n| n.0).collect();
        let mut cells = old_cells(w, &ids);
        cells.extend(nodes.iter().map(|n| n.1));
        w.edit_network::<Cables>(move |host| {
            for (e, p, data) in nodes {
                let _ = host.bind_node(e, p, NODE_CABLE, PowerNode::Cable(data));
            }
        })
        .map_err(|err| eyre!("{err}"))?;
        crate::world::redock_power(w, &cells, "cables bound");
        Ok(())
    })?;
    Ok(crate::held::hand_list(&handles)?)
}

/// Binds (or rebinds) `entity`'s node as a plain machine terminal at
/// `(x, y, z)`: a producer, an APC's own area terminal, or one of a SMES's
/// two terminals. `entity` must already exist (a `vg_component_bind` on
/// the matching component) -- unlike a cable, a machine terminal is never
/// topology-only.
/// @dm-signature (entity: num, x: num, y: num, z: num) -> num
#[auxmacros::bind("/proc/vg_power_bind_machine")]
fn power_bind_machine(
    entity: HostValue,
    x: HostValue,
    y: HostValue,
    z: HostValue,
) -> Result<HostValue> {
    let e = entity::decode(num(&entity)?)?;
    let p = cell(&x, &y, &z)?;
    with_world(|w| {
        w.edit_network::<Cables>(move |host| {
            let _ = host.bind_node(e, p, NODE_MACHINE, PowerNode::Machine);
        })
        .map_err(|err| eyre!("{err}"))
    })?;
    Ok(entity)
}

/// Bulk bind (`doc/rewrite/init_and_turfs.md` sec 4.6): [`power_bind_machine`]
/// for every entity in `entities`, with `coords` its `x, y, z` flattened, in
/// one topology edit. The handles are the machines' existing `vg_entity`s,
/// so nothing is minted. Bad entries (unbound handle, bad cell) are skipped.
/// Returns how many nodes were bound.
/// @dm-signature (entities: list(num), coords: list(num)) -> num
#[auxmacros::bind("/proc/vg_power_bind_machine_list")]
fn power_bind_machine_list(entities: HostValue, coords: HostValue) -> Result<HostValue> {
    let entities = entities.held_list()?;
    let coords = coords.held_list()?;
    if coords.len() != entities.len() * 3 {
        bail!("coords must hold 3 values per entity");
    }
    let mut nodes = Vec::with_capacity(entities.len());
    for (entity, xyz) in entities.iter().zip(coords.chunks_exact(3)) {
        let [x, y, z] = xyz else {
            unreachable!("chunks_exact(3)");
        };
        let (Ok(e), Ok(p)) = (num(entity).and_then(entity::decode), cell(x, y, z)) else {
            continue;
        };
        nodes.push((e, p));
    }
    let count = nodes.len();
    with_world(|w| {
        w.edit_network::<Cables>(move |host| {
            for (e, p) in nodes {
                let _ = host.bind_node(e, p, NODE_MACHINE, PowerNode::Machine);
            }
        })
        .map_err(|err| eyre!("{err}"))
    })?;
    #[allow(clippy::cast_precision_loss)]
    Ok(HostValue::from(count as f32))
}

/// Drops `entity`'s cable/machine node (the entity and any component it
/// holds are untouched; `entity_unbind`/`vg_component_detach` handle
/// those).
/// @dm-signature (entity: num) -> null
#[auxmacros::bind("/proc/vg_power_unbind_node")]
fn power_unbind_node(entity: HostValue) -> Result<HostValue> {
    let e = entity::decode(num(&entity)?)?;
    with_world(|w| {
        let old = old_cells(w, &[e]);
        w.edit_network::<Cables>(move |host| host.unbind_node(e))
            .map_err(|err| eyre!("{err}"))?;
        // A removed end's partner across a docked face may meet another end there.
        crate::world::redock_power(w, &old, "cable unbound");
        Ok(())
    })?;
    Ok(HostValue::null())
}

/// Batched destroy's one power release (`doc/rewrite/init_and_turfs.md`
/// §4.4 step 4): drops the node of every entity handle in `entities` in one
/// topology edit. Zero/null or bad entries are skipped.
/// @dm-signature (entities: list(num)) -> null
#[auxmacros::bind("/proc/vg_power_unbind_node_list")]
fn power_unbind_node_list(entities: HostValue) -> Result<HostValue> {
    let mut doomed = Vec::new();
    for v in entities.held_list()? {
        // Zero/null or bad handles are skipped (the rest still go).
        if let Ok(e) = num(&v).and_then(entity::decode) {
            doomed.push(e);
        }
    }
    if doomed.is_empty() {
        return Ok(HostValue::null());
    }
    with_world(|w| {
        let old = old_cells(w, &doomed);
        w.edit_network::<Cables>(move |host| {
            for e in doomed {
                host.unbind_node(e);
            }
        })
        .map_err(|err| eyre!("{err}"))?;
        crate::world::redock_power(w, &old, "cables unbound");
        Ok(())
    })?;
    Ok(HostValue::null())
}

/// Commits pending topology now, instead of at the next `vg_frame`
/// (an explosion or a construction burst wants its region split/merge
/// reflected before the next machinery tick reads it).
/// @dm-signature () -> null
#[auxmacros::bind("/proc/vg_power_commit")]
fn power_commit() -> Result<HostValue> {
    with_world(|w| {
        w.commit_network::<Cables>();
        Ok(())
    })?;
    Ok(HostValue::null())
}

/// `entity`'s region, `0` if it has none (never a runtime): a raw handle
/// plus one (`0` is DM's null), stable until the node's region changes.
/// @dm-signature (entity: num) -> num
#[auxmacros::bind("/proc/vg_power_region_of")]
fn power_region_of(entity: HostValue) -> Result<HostValue> {
    let Ok(e) = entity::decode(num(&entity)?) else {
        return Ok(HostValue::from(0.0f32));
    };
    #[allow(clippy::cast_precision_loss)]
    let id = with_world(|w| {
        let host = w.network::<Cables>().map_err(|err| eyre!("{err}"))?;
        Ok(host.region_of(e).map_or(0, |r| r.raw().bits() + 1))
    })? as f32;
    Ok(HostValue::from(id))
}

fn region_id(raw: u32) -> Result<RegionId<Cables>> {
    if raw == 0 {
        bail!("region 0 is null");
    }
    RawHandle::from_bits(raw - 1)
        .map(RegionId::<Cables>::from_raw)
        .ok_or_else(|| eyre!("bad region {raw}"))
}

/// A region's ledger: `avail, load, brown` (W, W, 0/1). Everything else
/// (a region's producers, consumers, SMES terminals) DM already knows --
/// it bound them.
///
/// `region` names a region as of DM's *last* poll of the node that gave it
/// that id (`vg_power_region_of`, `powernet.dm`'s `power_facade`); a split
/// or merge inside this very step's `vg_power_commit()` can retire that
/// exact region between polls (a merge's smaller side is gone, not
/// renamed -- there is no successor id to redirect to). That is a stale
/// handle, not an error: the caller (`/datum/powernet/refresh()`) already
/// treats "no info" as "nothing to update this step" and every live node
/// re-resolves its *current* region fresh next tick
/// (`power_refresh_network()`), so this returns `null` instead of
/// surfacing a runtime for the one tick the old id is dangling.
///
/// Only [`ArenaError::Stale`] (the slot was freed, maybe reused, since this
/// id was issued -- exactly a split/merge retiring it) is that legitimate
/// case. Every other [`ArenaError`] (`OutOfRange`: `region`'s raw bits never
/// named a region the arena ever allocated; `Full`: not even reachable from
/// a read) means a bad id reached here -- `region_id()` decoding garbage, or
/// a caller passing something that was never a `vg_power_region_of()`
/// result, not a split/merge timing race. Silently returning `null` for
/// that would mask exactly the bind-order bug this function's callers exist
/// to avoid, so it's asserted out in debug builds and still logged in
/// release (never surfaced as a DM runtime -- the caller's "no info this
/// step" handling is still the right recovery either way).
/// @dm-signature (region: num) -> list(num)
#[auxmacros::bind("/proc/vg_power_region_read")]
fn power_region_read(region: HostValue) -> Result<HostValue> {
    let r = region_id(whole(&region, "region")?)?;
    let ledger: Option<PowerLedger> = with_world(|w| {
        let host = w.network::<Cables>().map_err(|err| eyre!("{err}"))?;
        match host.network().region(r) {
            Ok(reg) => Ok(Some(*reg.payload())),
            Err(vg_core::network::NetError::Arena(vg_core::arena::ArenaError::Stale)) => Ok(None),
            Err(vg_core::network::NetError::Arena(bad)) => {
                let msg = format!(
                    "vg_power_region_read: region {r:?} ({bad}, raw handle {region:?}) -- \
                     not a split/merge race, a bad region id reached here"
                );
                debug_assert!(false, "{msg}");
                // Release: surfaced to DM's own runtime log (best-effort, the
                // same channel `ffi/src/gas.rs`'s duplicate-reaction-priority
                // warning uses) instead of silently returning null like the
                // legitimate `Stale` case above -- this is the one path this
                // function must not let go unnoticed.
                let sender = auxcallback::byond_callback_sender();
                drop(sender.try_send(Box::new(move || Err(eyre!("{msg}")))));
                Ok(None)
            }
            Err(err) => Err(eyre!("{err}")),
        }
    })?;
    let Some(ledger) = ledger else {
        return Ok(HostValue::null());
    };
    list([ledger.avail, ledger.load, f64::from(u8::from(ledger.brown))].map(|v: f64| v as f32))
}

// One consumer, the machinery service. This is delivery state only. On
// rollback or a missed acknowledgement send a complete replacement set.
// Never hold a pointer into the network across a topology edit.
#[derive(Default)]
struct LedgerDelivery {
    token: u32,
    sent: std::collections::BTreeMap<u32, ([f32; 3], bool)>,
    pass: bool,
    drawn: std::collections::BTreeSet<u32>,
}

thread_local! {
    static DELIVERY: std::cell::RefCell<LedgerDelivery> = Default::default();
}

pub(crate) fn reset_delivery() {
    DELIVERY.set(Default::default());
}

impl LedgerDelivery {
    fn update(&mut self, ack: u32, rows: impl Iterator<Item = (u32, [f32; 3])>) -> Vec<f32> {
        let full = self.token == 0 || self.token != ack;
        let mut out = vec![0.0, f32::from(u8::from(full))];
        // Flip a mark instead of rebuilding the entire ledger on idle frames.
        self.pass = !self.pass;
        for (id, sample) in rows {
            let last = self.sent.insert(id, (sample, self.pass));
            if full || last.map(|v| v.0) != Some(sample) || self.drawn.contains(&id) {
                out.extend([id as f32, 1.0, sample[0], sample[1], sample[2]]);
            }
        }
        self.sent.retain(|&id, (_, pass)| {
            if *pass != self.pass && !full {
                out.extend([id as f32, 0.0, 0.0, 0.0, 0.0]);
            }
            *pass == self.pass
        });
        self.drawn.clear();
        if full || out.len() > 2 {
            self.token = self.token % 16_777_215 + 1;
            if self.token == ack {
                self.token = self.token % 16_777_215 + 1;
            }
        }
        out[0] = self.token as f32;
        out
    }
}

/// Token, full flag, ledger end offset, ledger rows (id, present, supply, load, brown),
/// then machine entity and final region pairs for touched regions.
/// @dm-signature (ack: num) -> list
#[auxmacros::bind("/proc/vg_power_region_updates")]
fn power_region_updates(ack: HostValue) -> Result<HostValue> {
    let ack = whole(&ack, "ack")?;
    let rows = with_world(|w| {
        let transitions = w.drain_transitions::<Cables>();
        // The transition list and the raw events are parallel views of
        // the same commits. Power consumes the former exclusively.
        drop(w.drain_region_events::<Cables>());
        let host = w.network::<Cables>().map_err(|err| eyre!("{err}"))?;
        let samples = host.network().regions().map(|(id, reg)| {
            let p = reg.payload();
            (id.raw().bits() + 1, [p.avail as f32, p.load as f32, f32::from(u8::from(p.brown))])
        });
        let mut out = DELIVERY.with_borrow_mut(|d| d.update(ack, samples));
        let full = out[1] != 0.0;
        let mut touched = std::collections::BTreeSet::new();
        if full {
            touched.extend(host.regions().map(|r| r.raw().bits()));
        } else {
            touched.extend(transitions.iter().map(|t| t.region));
        }
        // Only final membership counts. A region can be split and then
        // merged again between two machinery ticks.
        let end = out.len() + 1;
        out.insert(2, end as f32);
        for bits in touched {
            let r = region_id(bits + 1)?;
            let Ok(reg) = host.network().region(r) else { continue };
            let target = if reg.members() > 1 { (bits + 1) as f32 } else { 0.0 };
            for entity in host.members(r) {
                if matches!(host.node_site(entity), Some((_, NODE_MACHINE))) {
                    out.extend([entity::entity_value(entity), target]);
                }
            }
        }
        if !full && out.len() > end && out[0] == ack as f32 {
            DELIVERY.with_borrow_mut(|d| {
                d.token = d.token % 16_777_215 + 1;
                out[0] = d.token as f32;
            });
        }
        Ok(out)
    })?;
    list(rows)
}

/// A cable's vertical reach follows a shifted deck link onto the shifted cell
/// (`doc/rewrite/proposals/continuous_space.md` step 4); unshifted links and
/// planar steps are unchanged.
#[cfg(test)]
#[test]
fn a_cable_reaches_up_onto_a_shifted_deck() {
    let p = pos(5, 5, 1);
    assert_eq!(step(p, Dir::UP.0, Vertical::levels(3, 0)), Some(pos(5, 5, 3)), "unshifted: the same x, y");
    let shifted = Vertical { up: 3, down: 0, up_shift: (2, -1), down_shift: (0, 0) };
    assert_eq!(step(p, Dir::UP.0, shifted), Some(pos(7, 4, 3)), "shifted: the shifted cell");
    assert_eq!(step(p, Dir::DOWN.0, shifted), None, "no deck below");
    assert_eq!(step(p, Dir::NORTH.0, shifted), Some(pos(5, 6, 1)), "a planar step ignores the vertical shift");
    let back = Vertical { up: 0, down: 1, up_shift: (0, 0), down_shift: (-2, 1) };
    assert_eq!(step(pos(7, 4, 3), Dir::DOWN.0, back), Some(p), "and back down");
    assert_eq!(reach(p, 0, Dir::UP.0, shifted), vec![(pos(7, 4, 3), Dir::DOWN.0)]);
}

#[cfg(test)]
#[test]
fn region_ack_recovers_and_draws_are_reconciled_even_after_reset() {
    let mut delivery = LedgerDelivery::default();
    assert_ne!(LedgerDelivery::default().update(1, std::iter::empty())[0], 1.0);
    let row = (42, [100.0, 20.0, 0.0]);
    let rows = || std::iter::once(row);
    assert_eq!(delivery.update(0, rows()), [1., 1., 42., 1., 100., 20., 0.]);
    assert_eq!(delivery.update(1, rows()), [1., 0.]);
    delivery.drawn.insert(42);
    assert_eq!(delivery.update(1, rows()), [2., 0., 42., 1., 100., 20., 0.]);
    assert_eq!(delivery.update(1, rows()), [3., 1., 42., 1., 100., 20., 0.]);
    assert_eq!(delivery.update(3, std::iter::empty()), [4., 0., 42., 0., 0., 0., 0.]);
    assert_eq!(delivery.update(4, std::iter::empty()), [4., 0.]);
}

/// Compare requested native regions against the exact samples held by DM.
/// Five numbers per row in both directions: id, present, available, load, brown.
/// No dirty flag to consume: a missed delivery is self-healing on the next step.
/// @dm-signature (samples: list(num)) -> list(num)
#[auxmacros::bind("/proc/vg_power_region_changes")]
fn power_region_changes(samples: HostValue) -> Result<HostValue> {
    let samples = samples.held_list()?;
    if samples.len() % 5 != 0 {
        bail!("expected five numbers per power region");
    }
    let changes = with_world(|w| {
        let host = w.network::<Cables>().map_err(|err| eyre!("{err}"))?;
        let mut changes = Vec::new();
        for row in samples.chunks_exact(5) {
            let id = whole(&row[0], "region")?;
            let r = region_id(id)?;
            let current = match host.network().region(r) {
                Ok(reg) => {
                    let ledger = reg.payload();
                    [1.0, ledger.avail as f32, ledger.load as f32, f32::from(u8::from(ledger.brown))]
                }
                Err(vg_core::network::NetError::Arena(vg_core::arena::ArenaError::Stale)) => [0.0; 4],
                Err(err) => return Err(eyre!("power region {id}: {err}")),
            };
            if current != [num(&row[1])?, num(&row[2])?, num(&row[3])?, num(&row[4])?] {
                changes.push(id as f32);
                changes.extend(current);
            }
        }
        Ok(changes)
    })?;
    list(changes)
}

/// Every entity with a node on `region` (the material power overlay's cable
/// enumeration, `powernet.dm`'s `rebuild_material_cache()`).
/// @dm-signature (region: num) -> list
#[auxmacros::bind("/proc/vg_power_region_members")]
fn power_region_members(region: HostValue) -> Result<HostValue> {
    let r = region_id(whole(&region, "region")?)?;
    let members = with_world(|w| {
        let host = w.network::<Cables>().map_err(|err| eyre!("{err}"))?;
        Ok(host.members(r))
    })?;
    list(members.into_iter().map(entity::entity_value))
}

/// How many nodes `region` holds, or 0 for a retired or bad id. O(1): the
/// region keeps its count. `power_refresh_network()` asks it of every power
/// machine each machine step to tell a real grid from a lone node, which
/// `vg_power_region_members` answered by building a DM list of the whole
/// station grid per machine.
/// @dm-signature (region: num) -> num
#[auxmacros::bind("/proc/vg_power_region_size")]
fn power_region_size(region: HostValue) -> Result<HostValue> {
    let r = region_id(whole(&region, "region")?)?;
    let n = with_world(|w| {
        let host = w.network::<Cables>().map_err(|err| eyre!("{err}"))?;
        Ok(host.network().region(r).map_or(0, |reg| reg.members()))
    })?;
    #[allow(clippy::cast_precision_loss)]
    Ok(HostValue::from(n as f32))
}

/// A mid-tick draw against `region`'s ledger, outside the normal
/// `ApcTick`/`PowerBalance` pass (the material power overlay paying its
/// resistive loss from the grid, `powernet.dm`'s `draw_power()`). Returns
/// what was delivered (never more than the region's remaining surplus).
/// @dm-health returns num
/// @dm-signature (region: num, watts: num) -> num
#[auxmacros::bind("/proc/vg_power_region_draw")]
fn power_region_draw(region: HostValue, watts: HostValue) -> Result<HostValue> {
    let r = region_id(whole(&region, "region")?)?;
    let amount = f64::from(num(&watts)?);
    let drawn = std::sync::Arc::new(std::sync::Mutex::new(0.0_f64));
    let out = drawn.clone();
    with_world(|w| {
        w.edit_network::<Cables>(move |host| {
            if let Ok(payload) = host.payload_mut(r) {
                let d = amount.min(payload.avail - payload.load).max(0.0);
                payload.load += d;
                *out.lock().expect("not poisoned") = d;
            }
        })
        .map_err(|err| eyre!("{err}"))
    })?;
    #[allow(clippy::cast_possible_truncation)]
    let d = *drawn.lock().expect("not poisoned") as f32;
    if d != 0.0 {
        DELIVERY.with_borrow_mut(|state| { state.drawn.insert(r.raw().bits() + 1); });
    }
    Ok(HostValue::from(d))
}

/// The real cable binds, for the dock tests (`crate::dock_tests`): a cable built, rebound or
/// removed through these takes the same path DM's does, re-evaluation of a docked face included.
#[cfg(all(test, feature = "inproc"))]
pub(crate) mod test_binds {
    use super::*;

    /// [`power_bind_cable`] with `shape` = `[x, y, z, d1, d2, up, down, link]`.
    pub(crate) fn bind_cable(e: vg_core::entity::EntityId, shape: [f32; 8]) -> Result<()> {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let [x, y, z, d1, d2, up, down, link] = shape.map(|v| v as u32);
        let p = pos(x, y, z);
        let (d1, d2) = (d1 as u8, d2 as u8);
        bind_cable_node(e, p, Cable { d1, d2, link, reach: reach(p, d1, d2, Vertical::levels(up, down)) })
    }

    /// [`power_unbind_node`].
    pub(crate) fn unbind(e: vg_core::entity::EntityId) -> Result<()> {
        power_unbind_node(HostValue::from(entity::entity_value(e)))?;
        Ok(())
    }
}
