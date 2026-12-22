//! The dock transaction's services on a live world (`doc/rewrite/proposals/local_grids.md`,
//! "Dock transaction and services"): a rotated berth (the ship's local north meets the
//! station's local west), room air through the matched faces only, power across a closed
//! hatch, a pipe pair that transfers a measured amount and splits on undock, and repeated
//! dock cycles with denied locks and aborts that leave no stale peer.
//!
//! The layout (1-based turf coordinates, one level):
//!
//! - `S` (2, 2): the ship's hatch cell in its stored (backing) coordinates, its north face
//!   the port. `H` (2, 3) is the home station cell behind that face in stored coordinates.
//! - At the rotated berth the ship's heading is East, so `S` displays at `B` (7, 7) and its
//!   north face meets `P` (8, 7) on `P`'s west face. `B` is the stored berth cell the ship
//!   covers (vacated terrain).
use std::time::{Duration, Instant};

use vg_core::entity::EntityId;
use vg_core::grid::{BlockKind, Dir, Face};
use vg_gas::cell::{GasCell, N};
use vg_gas::pipes::{PipeGas, Pipes};
use vg_power::{Cable, Cables, PowerNode};

use crate::world::{ShipLink, clear_ship_links, configure_for_test, set_ship_links, with_world};

const OWNER: u32 = 41;
const S: [u16; 3] = [2, 2, 1];
const H: [u16; 3] = [2, 3, 1];
const B: [u16; 3] = [7, 7, 1];
const P: [u16; 3] = [8, 7, 1];
const NORTH: [i32; 3] = [0, 1, 0];
const WEST: [i32; 3] = [-1, 0, 0];

fn index([x, y, z]: [u16; 3]) -> u32 {
    with_world(|w| {
        let dims = w.grid().map_err(|e| eyre::eyre!("{e}"))?.dims();
        dims.index(u32::from(x) - 1, u32::from(y) - 1, u32::from(z) - 1)
            .ok_or_else(|| eyre::eyre!("outside"))
    })
    .unwrap()
}

fn pack([x, y, z]: [u16; 3]) -> u32 {
    vg_power::dock::pack(u32::from(x), u32::from(y), u32::from(z))
}

/// The rotated berth: the ship's north face meets the station's west face.
fn rotated() -> Vec<ShipLink> {
    vec![ShipLink { cell: S, normal: NORTH, generation: 3, peer: Some((P, WEST, 0)) }]
}

/// The home berth: the plain stored neighbour on the opposite face.
fn home() -> Vec<ShipLink> {
    vec![ShipLink { cell: S, normal: NORTH, generation: 3, peer: Some((H, [0, -1, 0], 0)) }]
}

/// Detached: the face sealed.
fn sealed() -> Vec<ShipLink> {
    vec![ShipLink { cell: S, normal: NORTH, generation: 3, peer: None }]
}

/// A cable on `at` with ends `d1`/`d2`, its reach computed as the bind does
/// (orthogonal ends only here).
fn cable(at: [u16; 3], d1: u8, d2: u8, link: u32) -> Cable {
    let p = pack(at);
    let reach = [d1, d2]
        .into_iter()
        .filter(|&d| d != 0)
        .filter_map(|d| {
            let face = Face::ALL.into_iter().find(|f| f.bit() == d)?;
            Some((vg_power::dock::planar_step(p, face)?, Dir(d).reverse().0))
        })
        .collect();
    Cable { d1, d2, link, reach }
}

struct Rig {
    ship_wire: EntityId,
    plug: EntityId,
    home_wire: EntityId,
    home_socket: EntityId,
    berth_wire: EntityId,
    berth_socket: EntityId,
    ship_pipe: EntityId,
    berth_pipe: EntityId,
}

fn air(moles: f32) -> GasCell {
    let mut a = [0.0; N];
    a[0] = moles;
    GasCell::new(a, 293.15)
}

fn pipe_gas(moles: f32) -> PipeGas {
    let mut amounts = vg_gas::cell::GasFlux::default();
    amounts.moles[vg_gas::gas::ids::GAS_OXYGEN] = moles;
    amounts.energy = moles * 20.0 * 293.15;
    PipeGas::from_amounts(&amounts, 293.15)
}

fn build() -> Rig {
    configure_for_test(12, 12, 1).unwrap();
    let cells = [S, H, B, P].map(index);
    with_world(|w| {
        let key = crate::gas::turf_key()?;
        for (cell, moles) in cells.into_iter().zip([100.0, 60.0, 0.0, 10.0]) {
            crate::gas::register_cell(w, key, cell, air(moles), 2500.0, false, Some(0));
        }
        let ids: Vec<EntityId> = (0..8).map(|_| w.spawn().unwrap()).collect();
        let rig = Rig {
            ship_wire: ids[0],
            plug: ids[1],
            home_wire: ids[2],
            home_socket: ids[3],
            berth_wire: ids[4],
            berth_socket: ids[5],
            ship_pipe: ids[6],
            berth_pipe: ids[7],
        };
        let nodes = [
            // The ship's wire runs north to its port face; its plug is a contact knot.
            (rig.ship_wire, S, cable(S, 1, 2, 0)),
            (rig.plug, S, cable(S, 0, 2, 901)),
            // Home: a wire running south to the ship (stored-coordinate reach) and a socket.
            (rig.home_wire, H, cable(H, 1, 2, 0)),
            (rig.home_socket, H, cable(H, 0, 1, 902)),
            // The rotated berth: an east-west wire and a socket on P.
            (rig.berth_wire, P, cable(P, 4, 8, 0)),
            (rig.berth_socket, P, cable(P, 0, 4, 903)),
        ];
        w.edit_network::<Cables>(move |host| {
            for (e, at, c) in nodes {
                let _ = host.bind_node(e, pack(at), 0, PowerNode::Cable(c));
            }
        })
        .map_err(|e| eyre::eyre!("{e}"))?;
        let (sp, bp) = (rig.ship_pipe, rig.berth_pipe);
        w.edit_network::<Pipes>(move |host| {
            let _ = host.bind_node(sp, 0, 0, 70.0);
            let _ = host.bind_node(bp, 0, 0, 70.0);
        })
        .map_err(|e| eyre::eyre!("{e}"))?;
        w.commit_network::<Pipes>();
        w.edit_network::<Pipes>(move |host| {
            let (a, b) = (host.region_of(sp).unwrap(), host.region_of(bp).unwrap());
            *host.payload_mut(a).unwrap() = pipe_gas(100.0);
            *host.payload_mut(b).unwrap() = PipeGas::default();
        })
        .map_err(|e| eyre::eyre!("{e}"))?;
        w.step_blocking();
        Ok(rig)
    })
    .unwrap()
}

fn step(n: usize) {
    for _ in 0..n {
        with_world(|w| {
            w.step_blocking();
            Ok(())
        })
        .unwrap();
    }
}

fn moles(cell: [u16; 3]) -> f64 {
    let c = index(cell);
    with_world(|w| {
        let key = crate::gas::turf_key()?;
        Ok(f64::from(crate::gas::turf_read(w, key, c).map_or(0.0, |(g, _)| g.total_moles())))
    })
    .unwrap()
}

fn set_hatch(closed: bool) {
    let s = index(S);
    with_world(|w| {
        let mask = if closed { Dir::NORTH } else { Dir::NONE };
        w.edit_grid(|g| g.set_blocked(BlockKind::Air, s, mask))
            .map_err(|e| eyre::eyre!("{e}"))?;
        Ok(())
    })
    .unwrap();
}

fn power_region(e: EntityId) -> Option<u64> {
    with_world(|w| {
        w.commit_network::<Cables>();
        let host = w.network::<Cables>().map_err(|e| eyre::eyre!("{e}"))?;
        Ok(host.region_of(e).map(|r| u64::from(r.raw().bits())))
    })
    .unwrap()
}

fn owner_pairs() -> usize {
    with_world(|w| {
        let host = w.network::<Cables>().map_err(|e| eyre::eyre!("{e}"))?;
        Ok(host.pairs().iter().filter(|p| p.1 == OWNER).count())
    })
    .unwrap()
}

/// Draws `watts` on `drawer`'s region after giving `supplier`'s region
/// that much surplus: what was delivered (the region ledger `vg_power_region_draw` uses).
fn deliver(supplier: EntityId, drawer: EntityId, watts: f64) -> f64 {
    with_world(|w| {
        w.commit_network::<Cables>();
        let out = std::sync::Arc::new(std::sync::Mutex::new(0.0));
        let got = out.clone();
        w.edit_network::<Cables>(move |host| {
            let (Some(a), Some(b)) = (host.region_of(supplier), host.region_of(drawer)) else {
                return;
            };
            if let Ok(p) = host.payload_mut(a) {
                p.avail = watts;
                p.load = 0.0;
            }
            if let Ok(p) = host.payload_mut(b) {
                let d = watts.min(p.avail - p.load).max(0.0);
                p.load += d;
                *got.lock().unwrap() = d;
            }
            // Leave nothing behind for the next check.
            if let Ok(p) = host.payload_mut(a) {
                p.avail = 0.0;
                p.load = 0.0;
            }
        })
        .map_err(|e| eyre::eyre!("{e}"))?;
        Ok(*out.lock().unwrap())
    })
    .unwrap()
}

/// The far face each side of the ship's port reports now.
fn peers() -> (Option<(u32, Face)>, Option<(u32, Face)>, Option<(u32, Face)>) {
    let (s, h, p) = (index(S), index(H), index(P));
    with_world(|w| {
        let g = w.grid().map_err(|e| eyre::eyre!("{e}"))?;
        Ok((g.link(s, Face::North), g.link(h, Face::South), g.link(p, Face::West)))
    })
    .unwrap()
}

fn publish(links: &[ShipLink], exposed: bool) -> (u64, Duration) {
    let t = Instant::now();
    let rev = set_ship_links(OWNER, exposed, links).expect("the dock transaction is accepted");
    with_world(|w| {
        w.commit_network::<Cables>();
        Ok(())
    })
    .unwrap();
    (rev, t.elapsed())
}

fn pipe_pair(rig: &Rig, on: bool) {
    let (a, b) = (rig.ship_pipe, rig.berth_pipe);
    with_world(|w| {
        w.edit_network::<Pipes>(move |host| {
            if on {
                let _ = host.pair(OWNER, a, b);
            } else {
                host.unpair_owner(OWNER);
            }
        })
        .map_err(|e| eyre::eyre!("{e}"))?;
        w.commit_network::<Pipes>();
        Ok(())
    })
    .unwrap();
    step(1);
}

fn pipe_moles(e: EntityId) -> (f64, f64) {
    with_world(|w| {
        let host = w.network::<Pipes>().map_err(|e| eyre::eyre!("{e}"))?;
        let g = host.payload(host.region_of(e).unwrap()).unwrap();
        Ok((g.total(), g.energy))
    })
    .unwrap()
}

#[test]
fn a_rotated_berth_exchanges_air_only_through_its_open_matched_face_and_powers_across_a_closed_hatch() {
    let rig = build();
    let (s, b, p) = (index(S), index(B), index(P));
    let total = || moles(S) + moles(H) + moles(B) + moles(P);
    let before = total();
    // Docked, hatch closed: the faces are matched but sealed.
    set_hatch(true);
    publish(&rotated(), false);
    assert_eq!(peers(), (Some((p, Face::West)), None, Some((s, Face::North))));
    let (s0, h0, p0, b0) = (moles(S), moles(H), moles(P), moles(B));
    step(20);
    assert!((moles(S) - s0).abs() < 1e-3 && (moles(P) - p0).abs() < 1e-3, "sealed: no exchange");
    assert!((moles(H) - h0).abs() < 1e-3, "the displaced home neighbour is sealed");
    // Power crosses the closed hatch: matched wire ends and the contacts pair.
    assert_eq!(power_region(rig.ship_wire), power_region(rig.berth_wire));
    assert_eq!(power_region(rig.plug), power_region(rig.berth_socket));
    assert_ne!(power_region(rig.ship_wire), power_region(rig.home_wire), "the home reach is cut");
    assert_eq!(owner_pairs(), 2, "one wire pair and one contact pair");
    assert_eq!(deliver(rig.berth_wire, rig.ship_wire, 500.0), 500.0, "shore load is delivered");
    assert_eq!(deliver(rig.home_wire, rig.ship_wire, 500.0), 0.0, "nothing from the home berth");
    // Open the hatch: only the matched face exchanges.
    set_hatch(false);
    step(40);
    eprintln!("open hatch: S {} H {} B {} P {}", moles(S), moles(H), moles(B), moles(P));
    assert!(moles(P) > p0 + 1.0, "air crosses the open rotated face: {} -> {}", p0, moles(P));
    assert!((moles(H) - h0).abs() < 1e-3, "the home neighbour stays sealed");
    assert!((moles(B) - b0).abs() < 1e-3, "the covered berth cell is sealed from its old neighbour");
    assert!((total() - before).abs() < 1e-2, "air is conserved: {before} -> {}", total());
    // An isolated pipe across the dock transfers a measured amount.
    pipe_pair(&rig, true);
    let (merged, energy) = pipe_moles(rig.ship_pipe);
    assert_eq!(pipe_moles(rig.berth_pipe), (merged, energy), "one region across the dock");
    // Undock: seal and split. The pipe splits by volume, gas and energy kept.
    set_hatch(true);
    pipe_pair(&rig, false);
    let (ship, ship_energy) = pipe_moles(rig.ship_pipe);
    let (berth, berth_energy) = pipe_moles(rig.berth_pipe);
    assert!((ship + berth - 100.0).abs() < 1e-6, "moles kept across the split");
    assert!((ship_energy + berth_energy - energy).abs() < 1e-3, "energy kept across the split");
    assert!((berth - 50.0).abs() < 1e-6, "measured transfer: {berth} of 100 by equal volumes");
    publish(&sealed(), true);
    assert_eq!(peers().1, None, "the vacated home berth has no stale neighbour while detached");
    assert_eq!(peers().2.map(|(c, f)| (c, f)), Some((b, Face::East)), "the berth is plain again");
    assert_eq!(owner_pairs(), 0);
    assert_ne!(power_region(rig.ship_wire), power_region(rig.berth_wire));
    assert_ne!(power_region(rig.ship_wire), power_region(rig.home_wire), "detached: its own network");
    // The berth rejoins its own stored neighbour (P and B level out); the
    // ship takes and gives nothing.
    let (sp, station) = (moles(S), moles(P) + moles(B));
    step(20);
    assert!((moles(S) - sp).abs() < 1e-3, "nothing residual after departure");
    assert!((moles(P) + moles(B) - station).abs() < 1e-3, "the berth exchanges only with its own neighbour");
    assert_eq!(pipe_moles(rig.berth_pipe).0, berth, "no residual pipe flow");
}

#[test]
fn home_redock_pairs_the_shore_contacts_once_and_keeps_the_aligned_topology() {
    let rig = build();
    let (s, h) = (index(S), index(H));
    publish(&sealed(), true);
    assert_ne!(power_region(rig.ship_wire), power_region(rig.home_wire));
    let (rev, _) = publish(&home(), false);
    // Aligned home: the grid's own neighbours, no port face.
    assert_eq!(peers().0, Some((h, Face::South)));
    assert_eq!(peers().1, Some((s, Face::North)));
    assert_eq!(power_region(rig.ship_wire), power_region(rig.home_wire), "stored reach is back");
    assert_eq!(power_region(rig.plug), power_region(rig.home_socket));
    assert_eq!(owner_pairs(), 1, "only the contacts pair; wires already reach");
    // Clearing removes exactly once.
    assert!(clear_ship_links(OWNER, rev));
    assert!(!clear_ship_links(OWNER, rev));
    assert_eq!(owner_pairs(), 0);
}

#[test]
fn a_hundred_dock_cycles_with_denied_locks_and_aborts_leave_no_stale_peer() {
    let rig = build();
    let (s, h, b, p) = (index(S), index(H), index(B), index(P));
    set_hatch(true);
    let total = || moles(S) + moles(H) + moles(B) + moles(P);
    let gas = total();
    let pipes = pipe_moles(rig.ship_pipe).0 + pipe_moles(rig.berth_pipe).0;
    let mut worst = Duration::ZERO;
    let start = Instant::now();
    let mut cycles = 0;
    for i in 0..100 {
        // Undock (detach) and arrive at the rotated berth.
        worst = worst.max(publish(&sealed(), true).1);
        worst = worst.max(publish(&rotated(), false).1);
        assert_eq!(peers(), (Some((p, Face::West)), None, Some((s, Face::North))), "cycle {i}");
        assert_eq!(owner_pairs(), 2, "cycle {i}");
        assert_eq!(power_region(rig.ship_wire), power_region(rig.berth_wire), "cycle {i}");
        if i % 10 == 3 {
            // A denied lock: another owner claims the berth face. Nothing changes.
            let other = [ShipLink { cell: B, normal: [1, 0, 0], generation: 1, peer: Some((P, WEST, 0)) }];
            assert_eq!(set_ship_links(OWNER + 1, false, &other), None, "cycle {i}");
            assert_eq!(peers().2, Some((s, Face::North)), "cycle {i}: the lock holds");
            assert_eq!(owner_pairs(), 2, "cycle {i}");
        }
        pipe_pair(&rig, true);
        pipe_pair(&rig, false);
        // Depart again, then either abort home or return home.
        worst = worst.max(publish(&sealed(), true).1);
        assert_eq!(owner_pairs(), 0, "cycle {i}: no stale pair in flight");
        assert_eq!(peers().1, None, "cycle {i}");
        assert_eq!(peers().2, Some((b, Face::East)), "cycle {i}: no stale berth peer");
        if i % 7 == 5 {
            // An abort that fails after publishing reseals: the same sealed set again.
            worst = worst.max(publish(&sealed(), true).1);
        }
        let (rev, cost) = publish(&home(), false);
        worst = worst.max(cost);
        assert_eq!(peers().0, Some((h, Face::South)), "cycle {i}");
        assert_eq!(owner_pairs(), 1, "cycle {i}");
        assert_eq!(power_region(rig.ship_wire), power_region(rig.home_wire), "cycle {i}");
        step(1);
        if i == 99 {
            assert!(clear_ship_links(OWNER, rev));
            assert!(!clear_ship_links(OWNER, rev));
        }
        cycles += 1;
        assert!(start.elapsed() < Duration::from_secs(300), "cycle budget");
    }
    assert!((total() - gas).abs() < 1e-2, "room air unchanged: {gas} -> {}", total());
    let after = pipe_moles(rig.ship_pipe).0 + pipe_moles(rig.berth_pipe).0;
    assert!((after - pipes).abs() < 1e-6, "pipe gas unchanged: {pipes} -> {after}");
    assert_eq!(owner_pairs(), 0);
    assert_eq!(peers(), (Some((h, Face::South)), Some((s, Face::North)), Some((b, Face::East))));
    eprintln!("dock cycles: {cycles} in {:?}, worst publish + commit {worst:?}", start.elapsed());
}

// ---- Pipes matched by the dock transaction itself -------------------------------------------
//
// Pipe ends carry their placement on their node (the turf DM registered them at and their socket:
// facing, layer, family), so the transaction finds and pairs them with no help from the test.

use vg_gas::dock::Socket;

const REGULAR: u8 = 1;
const SUPPLY: u8 = 2;
const SCRUBBER: u8 = 4;
const DN: u8 = 1;
const DS: u8 = 2;
const DE: u8 = 4;
const DW: u8 = 8;

/// One placed pipe port: its turf, socket, volume and starting moles.
struct End {
    at: [u16; 3],
    socket: Socket,
    volume: f32,
    moles: f32,
}

fn port_end(at: [u16; 3], dirs: u8, layer: u8, family: u8, volume: f32, moles: f32) -> End {
    End { at, socket: Socket { dirs, layer, family }, volume, moles }
}

/// Binds `ends` as DM's upsert does (cell and socket on the node), each with its own gas.
fn place(ends: &[End]) -> Vec<EntityId> {
    with_world(|w| {
        let ids: Vec<EntityId> = ends.iter().map(|_| w.spawn().unwrap()).collect();
        let rows: Vec<_> = ends
            .iter()
            .zip(&ids)
            .map(|(e, &id)| (id, pack(e.at), e.socket.pack(), e.volume, e.moles))
            .collect();
        let bind = rows.clone();
        w.edit_network::<Pipes>(move |host| {
            for (id, cell, kind, volume, _) in bind {
                host.bind_node(id, cell, kind, volume).unwrap();
            }
        })
        .map_err(|e| eyre::eyre!("{e}"))?;
        w.commit_network::<Pipes>();
        w.edit_network::<Pipes>(move |host| {
            for (id, _, _, _, moles) in rows {
                let r = host.region_of(id).unwrap();
                *host.payload_mut(r).unwrap() = pipe_gas(moles);
            }
        })
        .map_err(|e| eyre::eyre!("{e}"))?;
        Ok(ids)
    })
    .unwrap()
}

/// A pipe edge DM declares (`vg_pipe_connect`), or removes.
fn declare(a: EntityId, b: EntityId, on: bool) {
    with_world(|w| {
        w.edit_network::<Pipes>(move |host| {
            if on {
                host.connect_entities(a, b).unwrap();
            } else {
                host.disconnect_entities(a, b);
            }
        })
        .map_err(|e| eyre::eyre!("{e}"))?;
        w.commit_network::<Pipes>();
        Ok(())
    })
    .unwrap();
}

fn region(e: EntityId) -> u32 {
    with_world(|w| {
        let host = w.network::<Pipes>().map_err(|e| eyre::eyre!("{e}"))?;
        Ok(host.region_of(e).unwrap().raw().bits())
    })
    .unwrap()
}

/// Moles and energy over the distinct regions of `ports`.
fn pipe_totals(ports: &[EntityId]) -> (f64, f64) {
    with_world(|w| {
        let host = w.network::<Pipes>().map_err(|e| eyre::eyre!("{e}"))?;
        let mut seen = Vec::new();
        let (mut moles, mut energy) = (0.0, 0.0);
        for &p in ports {
            let r = host.region_of(p).unwrap();
            if seen.contains(&r) {
                continue;
            }
            seen.push(r);
            let g = host.payload(r).unwrap();
            moles += g.total();
            energy += g.energy;
        }
        Ok((moles, energy))
    })
    .unwrap()
}

/// The owner's pipe pairs and the edges cuts hold now.
fn pipe_state() -> (usize, usize) {
    with_world(|w| {
        let host = w.network::<Pipes>().map_err(|e| eyre::eyre!("{e}"))?;
        Ok((host.pairs().iter().filter(|p| p.1 == OWNER).count(), host.held_edges().len()))
    })
    .unwrap()
}

#[test]
fn a_rotated_berth_pairs_matched_pipe_ends_across_a_closed_hatch_and_splits_them_on_undock() {
    let _ = build();
    // A straight pipe through the ship's hatch cell, joined to the home station's pipe by an
    // edge DM declared in stored coordinates; the rotated berth's pipe runs east-west.
    let ports = place(&[
        port_end(S, DN | DS, 2, REGULAR, 70.0, 100.0),
        port_end(H, DN | DS, 2, REGULAR, 70.0, 0.0),
        port_end(P, DE | DW, 2, REGULAR, 70.0, 0.0),
    ]);
    let (ship, home_pipe, berth) = (ports[0], ports[1], ports[2]);
    declare(ship, home_pipe, true);
    let (moles0, energy0) = pipe_totals(&ports);
    assert_eq!(region(ship), region(home_pipe));
    // Departure: the home edge is held across the sealed face, split by volume.
    publish(&sealed(), true);
    assert_eq!(pipe_state(), (0, 1), "no pair, the home edge held");
    assert_ne!(region(ship), region(home_pipe));
    let (carried, carried_energy) = pipe_totals(&[ship]);
    assert!((carried - 50.0).abs() < 1e-6, "the ship keeps its share: {carried}");
    // Arrival at the rotated berth with the hatch shut: the ends pair anyway.
    set_hatch(true);
    let _ = crate::pipes::take_dock_topology();
    publish(&rotated(), false);
    assert!(crate::pipes::take_dock_topology(), "DM is told once");
    assert!(!crate::pipes::take_dock_topology());
    assert_eq!(pipe_state(), (1, 1), "one pair; the home edge still held");
    assert_eq!(region(ship), region(berth), "one region across the closed hatch");
    assert_ne!(region(ship), region(home_pipe));
    step(10);
    // Undock: split once, by volume, gas and energy kept.
    publish(&sealed(), true);
    assert_eq!(pipe_state(), (0, 1));
    assert_ne!(region(ship), region(berth));
    let (b, b_energy) = pipe_totals(&[berth]);
    let (s, s_energy) = pipe_totals(&[ship]);
    assert!((b - carried / 2.0).abs() < 1e-6, "measured transfer: {b} of {carried} by equal volumes");
    assert!((s + b - carried).abs() < 1e-6 && (s_energy + b_energy - carried_energy).abs() < 1e-3);
    step(10);
    assert_eq!(pipe_totals(&[berth]).0, b, "no residual flow after departure");
    // Home again: the held edge holds again; nothing is paired at the plain berth.
    publish(&home(), false);
    assert_eq!(pipe_state(), (0, 0));
    assert_eq!(region(ship), region(home_pipe));
    assert_ne!(region(ship), region(berth));
    let (moles1, energy1) = pipe_totals(&ports);
    assert!((moles1 - moles0).abs() < 1e-6 && (energy1 - energy0).abs() < 1e-3, "pipe gas conserved");
}

#[test]
fn a_mismatched_pipe_family_is_refused_alone_and_the_rest_of_the_dock_goes_on() {
    let rig = build();
    let ports = place(&[
        port_end(S, DN, 3, SCRUBBER, 70.0, 40.0),
        port_end(S, DN | DS, 2, REGULAR, 70.0, 100.0),
        port_end(P, DW, 1, SUPPLY, 70.0, 5.0),
        port_end(P, DE | DW, 2, REGULAR, 70.0, 0.0),
    ]);
    let (scrubber, regular, supply, berth) = (ports[0], ports[1], ports[2], ports[3]);
    set_hatch(true);
    publish(&rotated(), false);
    assert_eq!(pipe_state().0, 1, "only the regular ends pair");
    assert_eq!(region(regular), region(berth));
    assert_ne!(region(scrubber), region(supply), "scrubbers never meet supply");
    assert_ne!(region(scrubber), region(berth));
    assert_eq!(pipe_totals(&[scrubber]).0, 40.0);
    assert_eq!(pipe_totals(&[supply]).0, 5.0);
    // The dock itself is whole: power still pairs across the closed hatch.
    assert_eq!(owner_pairs(), 2);
    assert_eq!(power_region(rig.ship_wire), power_region(rig.berth_wire));
}

#[test]
fn a_shut_valve_keeps_the_volumes_behind_it_apart_until_it_opens() {
    let _ = build();
    let inner = [2, 1, 1];
    // A tank inside the ship feeds a shut valve on the hatch cell: the valve's inner port faces
    // the tank, its seam port the hatch; a shut valve has no edge between them.
    let ports = place(&[
        port_end(inner, DN, 2, REGULAR, 1000.0, 500.0),
        port_end(S, DS, 2, REGULAR, 1.0, 0.0),
        port_end(S, DN, 2, REGULAR, 1.0, 0.0),
        port_end(P, DE | DW, 2, REGULAR, 70.0, 0.0),
    ]);
    let (tank, valve_in, valve_seam, berth) = (ports[0], ports[1], ports[2], ports[3]);
    declare(tank, valve_in, true);
    set_hatch(true);
    publish(&rotated(), false);
    assert_eq!(region(valve_seam), region(berth), "the seam port pairs");
    assert_ne!(region(tank), region(berth), "the shut valve keeps them apart");
    step(20);
    assert!((pipe_totals(&[tank]).0 - 500.0).abs() < 1e-6);
    assert_eq!(pipe_totals(&[berth]).0, 0.0, "nothing crosses a shut valve");
    // Opening the valve is a DM edge on one cell: never cut, it joins the berth.
    declare(valve_in, valve_seam, true);
    assert_eq!(region(tank), region(berth));
    // Shut it again and undock: the berth keeps exactly its volume share.
    declare(valve_in, valve_seam, false);
    publish(&sealed(), true);
    let b = pipe_totals(&[berth]).0;
    // Shutting splits {tank, inner port} from {seam port, berth} (71 of 1072 L), the undock the berth (70 of 71 L).
    let expected = 500.0 * 71.0 / (1000.0 + 1.0 + 1.0 + 70.0) * 70.0 / 71.0;
    assert!((b - expected).abs() < 1e-3, "berth {b}, expected {expected}");
    assert!((pipe_totals(&ports).0 - 500.0).abs() < 1e-6, "conserved");
}

#[test]
fn a_hundred_pipe_dock_cycles_conserve_gas_and_energy_and_leave_no_stale_edge() {
    let _ = build();
    let ports = place(&[
        port_end(S, DN | DS, 2, REGULAR, 70.0, 100.0),
        port_end(H, DN | DS, 2, REGULAR, 70.0, 30.0),
        port_end(P, DE | DW, 2, REGULAR, 70.0, 10.0),
        port_end(S, DN, 3, SCRUBBER, 70.0, 7.0),
    ]);
    let (ship, home_pipe, berth, scrubber) = (ports[0], ports[1], ports[2], ports[3]);
    declare(ship, home_pipe, true);
    set_hatch(true);
    let (moles0, energy0) = pipe_totals(&ports);
    for i in 0..100 {
        publish(&sealed(), true);
        assert_eq!(pipe_state(), (0, 1), "cycle {i}: departed");
        assert_ne!(region(ship), region(home_pipe), "cycle {i}");
        publish(&rotated(), false);
        assert_eq!(pipe_state(), (1, 1), "cycle {i}: docked");
        assert_eq!(region(ship), region(berth), "cycle {i}");
        assert_ne!(region(scrubber), region(berth), "cycle {i}");
        if i % 10 == 3 {
            let other = [ShipLink { cell: B, normal: [1, 0, 0], generation: 1, peer: Some((P, WEST, 0)) }];
            assert_eq!(set_ship_links(OWNER + 1, false, &other), None, "cycle {i}: denied");
            assert_eq!(pipe_state(), (1, 1), "cycle {i}: a denied lock changes no pipe");
        }
        step(1);
        publish(&sealed(), true);
        assert_eq!(pipe_state(), (0, 1), "cycle {i}: no stale pair");
        assert_ne!(region(ship), region(berth), "cycle {i}");
        if i % 7 == 5 {
            publish(&sealed(), true);
            assert_eq!(pipe_state(), (0, 1), "cycle {i}: an abort reseals once");
        }
        let (rev, _) = publish(&home(), false);
        assert_eq!(pipe_state(), (0, 0), "cycle {i}: home");
        assert_eq!(region(ship), region(home_pipe), "cycle {i}");
        assert_ne!(region(ship), region(berth), "cycle {i}");
        if i == 99 {
            assert!(clear_ship_links(OWNER, rev));
            assert!(!clear_ship_links(OWNER, rev));
            assert_eq!(pipe_state(), (0, 0));
        }
        let (moles, energy) = pipe_totals(&ports);
        assert!((moles - moles0).abs() < 1e-6, "cycle {i}: moles {moles0} -> {moles}");
        assert!((energy - energy0).abs() < 1e-2, "cycle {i}: energy {energy0} -> {energy}");
    }
}

/// A continuous-exterior page seam (`doc/rewrite/proposals/continuous_space.md` step 4) through the same transaction: DM's flat seam list
/// ([`crate::world::seam_links_of`]) joins the east cell of one level to the west cell of another. A room straddling it shares its air and
/// does not vent into the backing cells the seam displaced (vacuum reservoirs, as a page's ring and a deck's perimeter are); removing the seam
/// (an empty list) leaves each side on its own backing neighbour again. A malformed list changes nothing.
#[test]
fn a_page_seam_joins_cells_on_two_levels_and_seals_the_displaced_backing() {
    use crate::world::{SEAM_LINK_STRIDE, seam_links_of};
    const DECK: [u16; 3] = [11, 5, 1]; // the deck's last owned cell (its perimeter is x 12)
    const RIM: [u16; 3] = [12, 5, 1]; // the deck's perimeter seam: vacuum
    const PAGE: [u16; 3] = [2, 5, 2]; // the page's first cell on its backing level (its ring is x 1)
    const RING: [u16; 3] = [1, 5, 2]; // the page slot's ring: vacuum
    configure_for_test(12, 12, 2).unwrap();
    let [deck, rim, page, ring] = [DECK, RIM, PAGE, RING].map(index);
    with_world(|w| {
        let key = crate::gas::turf_key()?;
        crate::gas::register_cell(w, key, deck, air(100.0), 2500.0, false, Some(0));
        crate::gas::register_cell(w, key, page, air(0.0), 2500.0, false, Some(0));
        crate::gas::register_cell(w, key, rim, air(0.0), 2500.0, true, Some(0));
        crate::gas::register_cell(w, key, ring, air(0.0), 2500.0, true, Some(0));
        // The rest of the straddling room is walled: only the seam faces are open.
        for (cell, open) in [(deck, Dir::EAST), (page, Dir::WEST)] {
            let walls = Dir((Dir::NORTH.0 | Dir::SOUTH.0 | Dir::EAST.0 | Dir::WEST.0) & !open.0);
            w.edit_grid(|g| g.set_blocked(BlockKind::Air, cell, walls)).map_err(|e| eyre::eyre!("{e}"))?;
        }
        w.step_blocking();
        Ok(())
    })
    .unwrap();
    // DM sends x, y, z, face, peer x, y, z, peer face (BYOND directions: EAST 4, WEST 8).
    let row = [11.0, 5.0, 1.0, 4.0, 2.0, 5.0, 2.0, 8.0];
    assert_eq!(row.len(), SEAM_LINK_STRIDE);
    assert!(seam_links_of(&row[..7]).is_err(), "a short record is refused");
    assert!(seam_links_of(&[11.0, 5.0, 1.0, 5.0, 2.0, 5.0, 2.0, 8.0]).is_err(), "a diagonal is not a seam face");
    assert!(seam_links_of(&[11.0, 5.0, 1.0, 64.0, 2.0, 5.0, 2.0, 8.0]).is_err(), "nor is any other bit");
    assert!(
        set_ship_links(OWNER, false, &seam_links_of(&[11.0, 5.0, 1.0, 16.0, 2.0, 5.0, 2.0, 8.0]).unwrap()).is_none(),
        "UP parses, but the grid pairs it only with DOWN"
    );
    assert!(seam_links_of(&[0.0, 5.0, 1.0, 4.0, 2.0, 5.0, 2.0, 8.0]).is_err(), "0 is no turf coordinate");
    let links = seam_links_of(&row).unwrap();
    assert_eq!(links[0].peer.map(|p| p.1), Some(WEST));
    let total = || moles(DECK) + moles(PAGE) + moles(RIM) + moles(RING);
    let rev = set_ship_links(OWNER, false, &links).expect("the seam is accepted");
    assert!(rev > 0);
    let (d, p) = peers_of(deck, page);
    assert_eq!(d, Some((page, Face::West)), "the deck cell's east face leads to the page cell");
    assert_eq!(p, Some((deck, Face::East)), "and back");
    let before = moles(DECK) + moles(PAGE);
    step(8);
    let (a, b) = (moles(DECK), moles(PAGE));
    assert!(b > 1.0, "gas crossed the seam ({a} | {b})");
    assert!((a + b - before).abs() < 1e-3 * before, "the straddling room holds its gas ({before} -> {})", a + b);
    assert!(moles(RIM) < 1e-6 && moles(RING) < 1e-6, "nothing reached the displaced backing cells");
    assert!(total() > 0.0);
    // The seam removed: each cell is back on its own backing neighbour (vacuum), and the room vents.
    let gone = set_ship_links(OWNER, false, &seam_links_of(&[]).unwrap()).expect("the empty list removes the seam");
    assert!(gone > rev);
    let (d, _) = peers_of(deck, page);
    assert_eq!(d, Some((rim, Face::West)), "the deck cell meets its perimeter again");
    step(8);
    assert!(moles(DECK) + moles(PAGE) < 0.5 * before, "without the seam the room vents into the vacuum");
}

/// An unpaired page edge (`continuous_space.md` step 4: no resident page past it), as DM sends it (peer 0, 0, 0, 0): its face leads nowhere,
/// so the seam window stops there instead of reading the slot's ring and the next slot's storage; published exposed (as `vg_set_seam_links`
/// publishes), the page cell still vents to vacuum as it did into its ring, and nothing reaches the ring it displaced. A peer that is only
/// partly 0 is malformed.
#[test]
fn an_unpaired_page_edge_leads_nowhere_and_vents() {
    use crate::world::seam_links_of;
    const PAGE: [u16; 3] = [2, 5, 2]; // the page's first cell on its backing level (its ring is x 1)
    const RING: [u16; 3] = [1, 5, 2];
    configure_for_test(12, 12, 2).unwrap();
    let [page, ring] = [PAGE, RING].map(index);
    with_world(|w| {
        let key = crate::gas::turf_key()?;
        crate::gas::register_cell(w, key, page, air(100.0), 2500.0, false, Some(0));
        crate::gas::register_cell(w, key, ring, air(0.0), 2500.0, true, Some(0));
        let walls = Dir(Dir::NORTH.0 | Dir::SOUTH.0 | Dir::EAST.0);
        w.edit_grid(|g| g.set_blocked(BlockKind::Air, page, walls)).map_err(|e| eyre::eyre!("{e}"))?;
        w.step_blocking();
        Ok(())
    })
    .unwrap();
    assert!(seam_links_of(&[2.0, 5.0, 2.0, 8.0, 0.0, 5.0, 0.0, 0.0]).is_err(), "a peer partly 0 is refused");
    let links = seam_links_of(&[2.0, 5.0, 2.0, 8.0, 0.0, 0.0, 0.0, 0.0]).unwrap();
    assert_eq!(links[0].peer, None, "peer 0, 0, 0, 0 is unpaired");
    let before = moles(PAGE);
    let rev = set_ship_links(OWNER, true, &links).expect("the unpaired edge is accepted");
    assert!(rev > 0);
    with_world(|w| {
        let g = w.grid().map_err(|e| eyre::eyre!("{e}"))?;
        assert_eq!(g.link(page, Face::West), None, "the edge leads nowhere: the window stops at it");
        assert!(g.has_ports_near(page, 1), "and a walk beside it takes the window");
        assert_eq!(g.link(ring, Face::East), None, "the ring it displaced is sealed from it");
        Ok(())
    })
    .unwrap();
    step(8);
    assert!(moles(PAGE) < 0.5 * before, "the page cell vents to vacuum as it did into its ring ({before} -> {})", moles(PAGE));
    assert!(moles(RING) < 1e-6, "nothing reached the ring");
    set_ship_links(OWNER, false, &[]).expect("removed");
}

/// A hull face claimed by both a ship's dock and the continuous exterior's seam (`continuous_space.md` step 4): the seam publication yields the
/// contested faces ([`crate::world::set_links_yielding`]), publishes the rest atomically and leaves the ship's dock as it was (its faces still
/// lead to the ship); once the ship's connection is gone, publishing the same seam again takes every face.
#[test]
fn a_seam_yields_faces_a_ship_holds_and_takes_them_back_when_it_leaves() {
    use crate::world::{seam_links_of, set_links_yielding};
    const SEAM: u32 = OWNER + 7;
    configure_for_test(12, 12, 3).unwrap();
    // The seam: rows 3, 4 and 5 of the deck's east column (x 11, level 1) to a page's west column (x 2, level 2).
    let row = |y: f32| [11.0, y, 1.0, 4.0, 2.0, y, 2.0, 8.0];
    let flat: Vec<f32> = [3.0, 4.0, 5.0].into_iter().flat_map(row).collect();
    let seam = seam_links_of(&flat).unwrap();
    // A ship on level 3 docked at the deck's row 4 east face (aligned: its west face meets the deck's east face).
    let ship = vec![ShipLink { cell: [11, 4, 1], normal: [1, 0, 0], generation: 0, peer: Some(([5, 4, 3], [-1, 0, 0], 0)) }];
    let ship_rev = set_ship_links(OWNER, false, &ship).expect("the ship docks");
    let (published, refused) = set_links_yielding(SEAM, false, &seam).expect("the seam publishes what it can");
    assert!(published > ship_rev);
    assert_eq!(refused, vec![1], "the contested row (the second link) is left out");
    let [deck3, deck4, deck5] = [[11, 3, 1], [11, 4, 1], [11, 5, 1]].map(index);
    let [page3, page5, hull] = [[2, 3, 2], [2, 5, 2], [5, 4, 3]].map(index);
    with_world(|w| {
        let g = w.grid().map_err(|e| eyre::eyre!("{e}"))?;
        assert_eq!(g.link(deck3, Face::East), Some((page3, Face::West)), "an uncontested row is joined");
        assert_eq!(g.link(deck5, Face::East), Some((page5, Face::West)));
        assert_eq!(g.link(deck4, Face::East), Some((hull, Face::West)), "the ship keeps its face");
        assert_eq!(g.connection(OWNER).map(|c| c.revision), Some(ship_rev), "the ship's connection is untouched");
        Ok(())
    })
    .unwrap();
    // A seam that collides with itself is still malformed: nothing changes.
    let twice = seam_links_of(&[row(3.0), row(3.0)].concat()).unwrap();
    assert_eq!(set_links_yielding(SEAM, false, &twice), None);
    // The ship leaves; the seam is published again and takes the face back.
    set_ship_links(OWNER, false, &[]).expect("the ship undocks");
    let (again, none) = set_links_yielding(SEAM, false, &seam).expect("the whole seam publishes");
    assert!(again > published);
    assert!(none.is_empty());
    let page4 = index([2, 4, 2]);
    with_world(|w| {
        let g = w.grid().map_err(|e| eyre::eyre!("{e}"))?;
        assert_eq!(g.link(deck4, Face::East), Some((page4, Face::West)), "the face is the seam's now");
        Ok(())
    })
    .unwrap();
}

/// A deck link that is neither the next level nor unshifted (`doc/rewrite/proposals/continuous_space.md` step 4: noncontiguous deck slots and
/// shifted deck origins), through DM's z-link table ([`crate::gas::z_link_table_of`], the `vg_set_z_link_table` bind's parse): level 1 is linked
/// up to level 3 with its cells shifted by (+2, +1). Gas in a cell of level 1 rises into the shifted cell of level 3, not into the cell with the
/// same x, y on level 3, and nothing reaches level 2 (between them in storage); the total holds. A malformed table is refused.
#[test]
fn a_shifted_noncontiguous_deck_link_carries_gas_onto_the_shifted_cell() {
    use crate::gas::{Z_LINK_STRIDE, z_link_table_of};
    const LOW: [u16; 3] = [5, 5, 1];
    const HIGH: [u16; 3] = [7, 6, 3]; // LOW + (2, 1), two levels up
    const SAME_XY: [u16; 3] = [5, 5, 3];
    const BETWEEN: [u16; 3] = [5, 5, 2];
    configure_for_test(12, 12, 3).unwrap();
    let [low, high, same_xy, between] = [LOW, HIGH, SAME_XY, BETWEEN].map(index);
    // Level 1: up to level 3 shifted (+2, +1); level 2: unlinked; level 3: down to level 1 shifted back.
    let table = [3.0, 2.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, -2.0, -1.0];
    assert_eq!(table.len(), 3 * Z_LINK_STRIDE);
    assert!(z_link_table_of(&table[..5]).is_err(), "a short record is refused");
    assert!(z_link_table_of(&[4.0, 0.0, 0.0, 0.0, 0.0, 0.0]).is_err(), "a link past the table is refused");
    assert!(z_link_table_of(&[1.0, 0.5, 0.0, 0.0, 0.0, 0.0]).is_err(), "a fractional shift is refused");
    let links = z_link_table_of(&table).unwrap();
    with_world(|w| {
        w.edit_grid(|g| {
            for (z, (up, down)) in (0u32..).zip(links) {
                g.set_z_link_shifted(z, up, down);
            }
        })
        .map_err(|e| eyre::eyre!("{e}"))?;
        let key = crate::gas::turf_key()?;
        crate::gas::register_cell(w, key, low, air(100.0), 2500.0, false, Some(0));
        for cell in [high, same_xy, between] {
            crate::gas::register_cell(w, key, cell, air(0.0), 2500.0, false, Some(0));
        }
        // Planar faces walled: only the vertical link is open.
        let walls = Dir(Dir::NORTH.0 | Dir::SOUTH.0 | Dir::EAST.0 | Dir::WEST.0);
        for cell in [low, high, same_xy, between] {
            w.edit_grid(|g| g.set_blocked(BlockKind::Air, cell, walls)).map_err(|e| eyre::eyre!("{e}"))?;
        }
        {
            let g = w.grid().map_err(|e| eyre::eyre!("{e}"))?;
            assert_eq!(g.link(low, Face::Up), Some((high, Face::Down)), "up from level 1 is the shifted cell of level 3");
            assert_eq!(g.link(high, Face::Down), Some((low, Face::Up)), "and back down");
            assert_eq!(g.link(between, Face::Down), None, "level 2 is linked to nothing");
        }
        w.step_blocking();
        Ok(())
    })
    .unwrap();
    let before = moles(LOW) + moles(HIGH);
    step(12);
    let (a, b) = (moles(LOW), moles(HIGH));
    assert!(b > 1.0, "gas rose onto the shifted cell ({a} | {b})");
    assert!(moles(SAME_XY) < 1e-6, "nothing rose onto the unshifted cell above");
    assert!(moles(BETWEEN) < 1e-6, "nothing reached the level between them in storage");
    assert!((a + b - before).abs() < 1e-3 * before, "the column holds its gas ({before} -> {})", a + b);
}

/// A vertical seam link (`continuous_space.md` step 4, fifth pass design): two decks' pages on one backing level, which the level-wide z links
/// cannot join (a level cannot link to itself), as DM sends them (`UP` 16 with the peer's `DOWN` 32). Two columns on one level, each a lower
/// page cell under an upper page cell in another slot: gas rises through the column whose upper cell's floor is open and not through the one
/// whose floor is solid (air crosses a level only through the upper cell's open floor, its `DOWN` face); a cell beside the lower one in the
/// same slot and the cell of the neighbouring slot are untouched (the level is not linked to itself, nothing leaks sideways); the total holds;
/// removing the links stops the flow.
#[test]
fn a_vertical_seam_link_carries_gas_through_an_open_floor_only() {
    use crate::world::{seam_links_of, set_links_yielding};
    const LOW: [u16; 3] = [3, 5, 1]; // deck 1's page cell
    const HIGH: [u16; 3] = [9, 5, 1]; // deck 2's page cell over it, on the same level, another slot
    const LOW_SOLID: [u16; 3] = [3, 7, 1];
    const HIGH_SOLID: [u16; 3] = [9, 7, 1]; // its floor is solid
    const BESIDE: [u16; 3] = [4, 5, 1]; // the lower page's next cell
    const NEXT_SLOT: [u16; 3] = [10, 5, 1]; // the upper page's next cell
    configure_for_test(12, 12, 1).unwrap();
    let [low, high, low_solid, high_solid, beside, next_slot] = [LOW, HIGH, LOW_SOLID, HIGH_SOLID, BESIDE, NEXT_SLOT].map(index);
    let walls = Dir(Dir::NORTH.0 | Dir::SOUTH.0 | Dir::EAST.0 | Dir::WEST.0);
    with_world(|w| {
        // A backing level has no deck link (SSair's table leaves it unlinked): nothing up or down but what the connection gives.
        w.edit_grid(|g| g.set_z_link(0, None, None)).map_err(|e| eyre::eyre!("{e}"))?;
        let key = crate::gas::turf_key()?;
        for (cell, moles) in [(low, 100.0), (high, 0.0), (low_solid, 100.0), (high_solid, 0.0), (beside, 0.0), (next_slot, 0.0)] {
            crate::gas::register_cell(w, key, cell, air(moles), 2500.0, false, Some(0));
        }
        // Planar faces walled: only the vertical link is open. The solid column's upper cell blocks its floor (DM's FACE_DOWN).
        for cell in [low, high, low_solid, beside, next_slot] {
            w.edit_grid(|g| g.set_blocked(BlockKind::Air, cell, walls)).map_err(|e| eyre::eyre!("{e}"))?;
        }
        w.edit_grid(|g| g.set_blocked(BlockKind::Air, high_solid, Dir(walls.0 | Dir::DOWN.0))).map_err(|e| eyre::eyre!("{e}"))?;
        w.step_blocking();
        Ok(())
    })
    .unwrap();
    let flat: Vec<f32> = [[3.0, 5.0, 1.0, 16.0, 9.0, 5.0, 1.0, 32.0], [3.0, 7.0, 1.0, 16.0, 9.0, 7.0, 1.0, 32.0]].concat();
    let links = seam_links_of(&flat).unwrap();
    assert_eq!(links[0].normal, [0, 0, 1]);
    assert_eq!(links[0].peer.map(|p| p.1), Some([0, 0, -1]));
    let (rev, left) = set_links_yielding(OWNER, true, &links).expect("the vertical links are accepted");
    assert!(rev > 0 && left.is_empty());
    with_world(|w| {
        let g = w.grid().map_err(|e| eyre::eyre!("{e}"))?;
        assert_eq!(g.link(low, Face::Up), Some((high, Face::Down)));
        assert_eq!(g.link(high, Face::Down), Some((low, Face::Up)));
        assert_eq!(g.link(beside, Face::Up), None, "the level is not linked to itself: a cell beside has nothing above");
        assert_eq!(g.link(next_slot, Face::Down), None);
        assert!(!g.has_ports_near(low, 2), "no seam window for the planar walks");
        Ok(())
    })
    .unwrap();
    let column = || moles(LOW) + moles(HIGH);
    let before = column();
    let solid_before = moles(LOW_SOLID) + moles(HIGH_SOLID);
    step(12);
    let (a, b) = (moles(LOW), moles(HIGH));
    assert!(b > 1.0, "gas rose through the open floor ({a} | {b})");
    assert!((a + b - before).abs() < 1e-3 * before, "the column holds its gas ({before} -> {})", a + b);
    assert!(moles(HIGH_SOLID) < 1e-6, "nothing rose through the solid floor ({})", moles(HIGH_SOLID));
    assert!((moles(LOW_SOLID) - solid_before).abs() < 1e-3, "the solid column kept its gas below");
    assert!(moles(BESIDE) < 1e-6 && moles(NEXT_SLOT) < 1e-6, "nothing leaked into the cell beside or the next slot");
    // Removed: the column is two cells again, and what each holds stays.
    set_links_yielding(OWNER, true, &[]).expect("the empty list removes the links");
    with_world(|w| {
        let g = w.grid().map_err(|e| eyre::eyre!("{e}"))?;
        assert_eq!(g.link(low, Face::Up), None, "unlinked again");
        Ok(())
    })
    .unwrap();
    with_world(|w| {
        let key = crate::gas::turf_key()?;
        crate::gas::register_cell(w, key, high, air(0.0), 2500.0, false, None);
        Ok(())
    })
    .unwrap();
    let held = moles(LOW);
    step(12);
    assert!(moles(HIGH) < 1e-6, "with the link gone nothing rises ({})", moles(HIGH));
    assert!((moles(LOW) - held).abs() < 1e-3, "and the lower cell keeps its gas");
}

/// Cable and pipe ends pair across a vertical seam link as across a planar one: a cable running `UP` on the lower page's cell joins a cable
/// running `DOWN` on the upper page's cell (one power region), an upward pipe's end (socket `UP`) joins the downward pipe's end over it, a pipe
/// that opens only sideways on the upper cell stays apart, and removing the link splits both once.
#[test]
fn a_vertical_seam_link_pairs_cable_and_pipe_ends() {
    use crate::world::{seam_links_of, set_links_yielding};
    const LOW: [u16; 3] = [3, 5, 1];
    const HIGH: [u16; 3] = [9, 5, 1];
    const UP: u8 = 16;
    const DOWN: u8 = 32;
    configure_for_test(12, 12, 1).unwrap();
    let (riser, faller) = with_world(|w| {
        let (riser, faller) = (w.spawn().unwrap(), w.spawn().unwrap());
        w.edit_network::<Cables>(move |host| {
            let _ = host.bind_node(riser, pack(LOW), 0, PowerNode::Cable(cable(LOW, 1, UP, 0)));
            let _ = host.bind_node(faller, pack(HIGH), 0, PowerNode::Cable(cable(HIGH, 2, DOWN, 0)));
        })
        .map_err(|e| eyre::eyre!("{e}"))?;
        w.step_blocking();
        Ok((riser, faller))
    })
    .unwrap();
    let ports = place(&[
        port_end(LOW, DN | UP, 2, REGULAR, 70.0, 100.0),
        port_end(HIGH, DS | DOWN, 2, REGULAR, 70.0, 0.0),
        port_end(HIGH, DE | DW, 2, REGULAR, 70.0, 0.0),
    ]);
    let (up_pipe, down_pipe, side_pipe) = (ports[0], ports[1], ports[2]);
    assert_eq!(Socket::unpack(Socket { dirs: DN | UP, layer: 2, family: REGULAR }.pack()).map(|s| s.dirs), Some(DN | UP), "the socket keeps UP");
    assert_ne!(power_region(riser), power_region(faller), "apart before the link");
    assert_ne!(region(up_pipe), region(down_pipe));
    let links = seam_links_of(&[3.0, 5.0, 1.0, 16.0, 9.0, 5.0, 1.0, 32.0]).unwrap();
    let (moles0, energy0) = pipe_totals(&ports);
    set_links_yielding(OWNER, true, &links).expect("the vertical link is accepted");
    assert_eq!(power_region(riser), power_region(faller), "the cable ends meet across the vertical link");
    assert_eq!(owner_pairs(), 1, "one cable pair");
    assert_eq!(region(up_pipe), region(down_pipe), "the upward pipe meets the downward pipe over it");
    assert_ne!(region(side_pipe), region(down_pipe), "a pipe that opens only sideways stays apart");
    assert_eq!(pipe_state().0, 1, "one pipe pair");
    step(4);
    set_links_yielding(OWNER, true, &[]).expect("the link is removed");
    assert_ne!(power_region(riser), power_region(faller), "split once the link goes");
    assert_eq!(owner_pairs(), 0);
    assert_ne!(region(up_pipe), region(down_pipe));
    assert_eq!(pipe_state().0, 0);
    let (moles1, energy1) = pipe_totals(&ports);
    assert!((moles1 - moles0).abs() < 1e-6 && (energy1 - energy0).abs() < 1e-3, "pipe gas conserved ({moles0} -> {moles1})");
}

fn peers_of(a: u32, b: u32) -> (Option<(u32, Face)>, Option<(u32, Face)>) {
    with_world(|w| {
        let g = w.grid().map_err(|e| eyre::eyre!("{e}"))?;
        Ok((g.link(a, Face::East), g.link(b, Face::West)))
    })
    .unwrap()
}

// ---- Dynamic utility connections: a change on a docked face, after the dock ------------------
//
// Building, rotating, replacing or removing a cable end or a pipe port while docked goes through
// the real binds (`power::test_binds`, `pipes::test_binds`), which re-evaluate the links on the
// changed cells with the dock transaction's own matching: kept, split once, paired once.

use crate::pipes::test_binds as pipe_binds;
use crate::power::test_binds as power_binds;

/// A cable shape for [`power_binds::bind_cable`] at `at`.
fn shape(at: [u16; 3], d1: u8, d2: u8, link: u32) -> [f32; 8] {
    let [x, y, z] = at.map(f32::from);
    #[allow(clippy::cast_precision_loss)]
    [x, y, z, f32::from(d1), f32::from(d2), 0.0, 0.0, link as f32]
}

fn spawn() -> EntityId {
    with_world(|w| Ok(w.spawn().unwrap())).unwrap()
}

/// The owner's power pair tokens, sorted (a kept pair keeps its token).
fn power_tokens() -> Vec<u64> {
    with_world(|w| {
        let host = w.network::<Cables>().map_err(|e| eyre::eyre!("{e}"))?;
        let mut t: Vec<u64> = host.pairs().iter().filter(|p| p.1 == OWNER).map(|p| p.0).collect();
        t.sort_unstable();
        Ok(t)
    })
    .unwrap()
}

fn pipe_tokens() -> Vec<u64> {
    with_world(|w| {
        let host = w.network::<Pipes>().map_err(|e| eyre::eyre!("{e}"))?;
        let mut t: Vec<u64> = host.pairs().iter().filter(|p| p.1 == OWNER).map(|p| p.0).collect();
        t.sort_unstable();
        Ok(t)
    })
    .unwrap()
}

#[test]
fn cable_ends_built_rotated_replaced_and_removed_while_docked_are_matched_again() {
    let rig = build();
    set_hatch(true);
    publish(&rotated(), false);
    assert_eq!(owner_pairs(), 2);
    assert_eq!(power_region(rig.ship_wire), power_region(rig.berth_wire));
    // A republish of the same berth (a hull face republished) keeps every pair as it is.
    let tokens = power_tokens();
    publish(&rotated(), false);
    assert_eq!(power_tokens(), tokens, "an unchanged dock splits and re-pairs nothing");
    // Rotate the berth wire north-south: it no longer runs to the seam, its pair splits once.
    power_binds::bind_cable(rig.berth_wire, shape(P, 1, 2, 0)).unwrap();
    assert_eq!(owner_pairs(), 1, "only the contacts stay paired");
    assert_ne!(power_region(rig.ship_wire), power_region(rig.berth_wire));
    assert_eq!(deliver(rig.berth_wire, rig.ship_wire, 500.0), 0.0, "a rotated wire carries nothing across");
    // Build a new stub running west on the berth cell: it pairs with the ship wire at once.
    let stub = spawn();
    power_binds::bind_cable(stub, shape(P, 0, 8, 0)).unwrap();
    assert_eq!(owner_pairs(), 2);
    assert_eq!(power_region(rig.ship_wire), power_region(stub));
    // Rotate the old wire back: the ship's end is taken, so it pairs with nothing (each end pairs once).
    power_binds::bind_cable(rig.berth_wire, shape(P, 4, 8, 0)).unwrap();
    assert_eq!(owner_pairs(), 2, "an end joins at most one dock pair");
    // Remove the stub: the ship wire's partner is gone and the old wire takes its place.
    power_binds::unbind(stub).unwrap();
    assert_eq!(owner_pairs(), 2);
    assert_eq!(power_region(rig.ship_wire), power_region(rig.berth_wire));
    assert_eq!(deliver(rig.berth_wire, rig.ship_wire, 500.0), 500.0, "shore load is delivered again");
    // Replace the ship's plug: the contact pair goes with the old plug and comes back with the new one.
    power_binds::unbind(rig.plug).unwrap();
    assert_eq!(owner_pairs(), 1);
    let plug = spawn();
    power_binds::bind_cable(plug, shape(S, 0, 2, 901)).unwrap();
    assert_eq!(owner_pairs(), 2);
    assert_eq!(power_region(plug), power_region(rig.berth_socket));
    // Undock: every pair splits once.
    publish(&sealed(), true);
    assert_eq!(owner_pairs(), 0);
    assert_ne!(power_region(plug), power_region(rig.berth_socket));
}

#[test]
fn pipe_ports_built_rotated_replaced_and_removed_while_docked_are_matched_again() {
    let _ = build();
    set_hatch(true);
    let ports = place(&[
        port_end(S, DN | DS, 2, REGULAR, 70.0, 100.0),
        port_end(P, DE | DW, 2, REGULAR, 70.0, 0.0),
    ]);
    let (ship, berth) = (ports[0], ports[1]);
    publish(&rotated(), false);
    assert_eq!(pipe_state().0, 1);
    assert_eq!(region(ship), region(berth));
    let (moles0, energy0) = pipe_totals(&ports);
    // A republish of the same berth keeps the pair: no split and re-merge.
    let tokens = pipe_tokens();
    publish(&rotated(), false);
    assert_eq!(pipe_tokens(), tokens, "an unchanged dock splits and re-pairs nothing");
    // Rotate the berth port north-south (DM re-registers it with its new socket): split once, by volume.
    let _ = crate::pipes::take_dock_topology();
    pipe_binds::upsert(berth, 70.0, P, Socket { dirs: DN | DS, layer: 2, family: REGULAR }.pack()).unwrap();
    pipe_binds::commit().unwrap();
    assert!(crate::pipes::take_dock_topology(), "DM hears of the split");
    assert_eq!(pipe_state().0, 0);
    assert_ne!(region(ship), region(berth));
    let (moles, energy) = pipe_totals(&ports);
    assert!((moles - moles0).abs() < 1e-6 && (energy - energy0).abs() < 1e-3, "split keeps gas and energy");
    assert!((pipe_totals(&[berth]).0 - 50.0).abs() < 1e-6, "the berth keeps its volume share");
    // Rotate it back: paired again, once.
    pipe_binds::upsert(berth, 70.0, P, Socket { dirs: DE | DW, layer: 2, family: REGULAR }.pack()).unwrap();
    pipe_binds::commit().unwrap();
    assert_eq!(pipe_state().0, 1);
    assert_eq!(region(ship), region(berth));
    // Build a second port facing the seam while the first holds the pair: it waits.
    let spare = spawn();
    pipe_binds::upsert(spare, 70.0, P, Socket { dirs: DW, layer: 2, family: REGULAR }.pack()).unwrap();
    pipe_binds::commit().unwrap();
    assert_eq!(pipe_state().0, 1, "an end joins at most one dock pair");
    assert_ne!(region(spare), region(ship));
    // Remove the paired port: the spare takes its place across the seam.
    let (before, _) = pipe_totals(&[ship]);
    pipe_binds::remove(berth).unwrap();
    pipe_binds::commit().unwrap();
    assert_eq!(pipe_state().0, 1);
    assert_eq!(region(spare), region(ship), "the replacement pairs at once");
    let (after, _) = pipe_totals(&[ship]);
    assert!((after - before * 70.0 / 140.0).abs() < 1e-3, "the removed port took only its own share: {before} -> {after}");
    // A port moved off the face (re-registered on another cell) splits.
    pipe_binds::upsert(spare, 70.0, B, Socket { dirs: DW, layer: 2, family: REGULAR }.pack()).unwrap();
    pipe_binds::commit().unwrap();
    assert_eq!(pipe_state().0, 0, "an end that left the face is split");
    // Undock: nothing left to split.
    publish(&sealed(), true);
    assert_eq!(pipe_state().0, 0);
}

#[test]
fn a_manifold_and_a_pump_at_a_docked_face_pair_only_their_facing_ports() {
    let _ = build();
    set_hatch(true);
    // On the ship's hatch cell a pump: its inner port faces south (into the ship), its outlet north (the seam), no edge
    // between them (a device). On the berth a manifold opening north, south and west.
    let ports = place(&[
        port_end(S, DS, 2, REGULAR, 200.0, 40.0),
        port_end(S, DN, 2, REGULAR, 200.0, 0.0),
        port_end(P, DN | DS | DW, 2, REGULAR, 105.0, 10.0),
    ]);
    let (pump_in, pump_out, manifold) = (ports[0], ports[1], ports[2]);
    publish(&rotated(), false);
    assert_eq!(pipe_state().0, 1);
    assert_eq!(region(pump_out), region(manifold), "the pump's outlet pairs with the manifold");
    assert_ne!(region(pump_in), region(manifold), "the pump's inlet stays on the ship's side");
    // Swap them while docked: the pump comes off the hatch, a manifold goes on, and a pump goes on the berth.
    pipe_binds::remove(pump_in).unwrap();
    pipe_binds::remove(pump_out).unwrap();
    pipe_binds::commit().unwrap();
    assert_eq!(pipe_state().0, 0, "the pump's pair went with it");
    let ship_manifold = spawn();
    pipe_binds::upsert(ship_manifold, 105.0, S, Socket { dirs: DN | DE | DW, layer: 2, family: REGULAR }.pack()).unwrap();
    pipe_binds::remove(manifold).unwrap();
    let (berth_in, berth_out) = (spawn(), spawn());
    pipe_binds::upsert(berth_in, 200.0, P, Socket { dirs: DW, layer: 2, family: REGULAR }.pack()).unwrap();
    pipe_binds::upsert(berth_out, 200.0, P, Socket { dirs: DE, layer: 2, family: REGULAR }.pack()).unwrap();
    pipe_binds::commit().unwrap();
    assert_eq!(pipe_state().0, 1);
    assert_eq!(region(ship_manifold), region(berth_in), "the berth pump's inlet faces the seam and pairs");
    assert_ne!(region(ship_manifold), region(berth_out));
    publish(&sealed(), true);
    assert_eq!(pipe_state().0, 0);
}

#[test]
fn a_failed_undock_is_reported_with_what_it_left_and_settled_at_the_next_frame() {
    use crate::world::{FAIL_DOCK_SERVICE, REPORTED, dock_services_unsettled, settle_dock_services};
    let rig = build();
    set_hatch(true);
    let ports = place(&[
        port_end(S, DN | DS, 2, REGULAR, 70.0, 100.0),
        port_end(P, DE | DW, 2, REGULAR, 70.0, 0.0),
    ]);
    let (ship, berth) = (ports[0], ports[1]);
    let (sealed_rev, _) = publish(&sealed(), true);
    // A dock whose pipe edit fails rolls everything back: the grid to the sealed connection, at the revision the
    // caller still holds, and power with it.
    FAIL_DOCK_SERVICE.with_borrow_mut(|f| f.push("pipes"));
    assert_eq!(set_ship_links(OWNER, false, &rotated()), None, "the failed dock is refused");
    assert_eq!(peers().0, None, "the grid is back on the sealed face");
    assert_eq!(owner_pairs(), 0, "the power pairs the failed dock made were split again");
    assert_eq!(pipe_state().0, 0);
    assert!(!dock_services_unsettled(OWNER));
    assert!(clear_ship_links(OWNER, sealed_rev), "the rollback kept the revision the caller holds");
    let (rev, _) = publish(&rotated(), false);
    assert_eq!(owner_pairs(), 2);
    assert_eq!(pipe_state().0, 1);
    let (moles0, _) = pipe_totals(&ports);
    // The undock's power edit fails twice (at once and on its retry): reported with what it left, never dropped.
    REPORTED.with_borrow_mut(Vec::clear);
    FAIL_DOCK_SERVICE.with_borrow_mut(|f| f.extend(["power", "power"]));
    assert!(clear_ship_links(OWNER, rev), "the grid removed the connection");
    let reported = REPORTED.with_borrow(Clone::clone);
    assert_eq!(reported.len(), 1, "{reported:?}");
    assert!(
        reported[0].contains("left connected") && reported[0].contains("power pairs") && reported[0].contains("pipe pairs"),
        "{}",
        reported[0]
    );
    assert!(dock_services_unsettled(OWNER));
    assert_eq!(owner_pairs(), 2, "left connected until it settles");
    assert!(!clear_ship_links(OWNER, rev), "the connection is removed once");
    // The next frame rolls forward to the grid: every pair splits once, gas kept.
    settle_dock_services();
    assert!(!dock_services_unsettled(OWNER));
    assert_eq!(owner_pairs(), 0);
    assert_eq!(pipe_state().0, 0);
    assert_ne!(region(ship), region(berth));
    assert_ne!(power_region(rig.ship_wire), power_region(rig.berth_wire));
    assert!((pipe_totals(&ports).0 - moles0).abs() < 1e-6, "gas kept across the late split");
    assert_eq!(REPORTED.with_borrow(Vec::len), 1, "settling reports nothing more");
    // A frame with nothing unsettled is free and changes nothing.
    settle_dock_services();
    assert_eq!(owner_pairs(), 0);
}

#[test]
fn a_hull_breach_and_its_repair_republish_faces_docked_and_detached() {
    let rig = build();
    // An interior cell I with a hull cell X to its east (a wall), and a station cell Q a breach can open to at a berth.
    const I: [u16; 3] = [4, 4, 1];
    const X: [u16; 3] = [5, 4, 1];
    const Q: [u16; 3] = [10, 10, 1];
    let (i, x, q) = (index(I), index(X), index(Q));
    with_world(|w| {
        let key = crate::gas::turf_key()?;
        crate::gas::register_cell(w, key, i, air(100.0), 2500.0, false, Some(0));
        crate::gas::register_cell(w, key, x, air(0.0), 2500.0, false, Some(0));
        crate::gas::register_cell(w, key, q, air(0.0), 2500.0, false, Some(0));
        let all = Dir(Dir::NORTH.0 | Dir::SOUTH.0 | Dir::EAST.0 | Dir::WEST.0);
        w.edit_grid(|g| {
            g.set_blocked(BlockKind::Air, i, Dir(Dir::NORTH.0 | Dir::SOUTH.0 | Dir::WEST.0));
            g.set_blocked(BlockKind::Air, x, all);
            g.set_blocked(BlockKind::Air, q, Dir(Dir::NORTH.0 | Dir::SOUTH.0 | Dir::EAST.0));
        })
        .map_err(|e| eyre::eyre!("{e}"))?;
        w.step_blocking();
        Ok(())
    })
    .unwrap();
    const EAST: [i32; 3] = [1, 0, 0];
    let with = |mut links: Vec<ShipLink>, extra: ShipLink| {
        links.push(extra);
        links
    };
    let hull = |peer| ShipLink { cell: X, normal: EAST, generation: 3, peer };
    let breach = |peer| ShipLink { cell: I, normal: EAST, generation: 4, peer };
    // Docked: the hatch face pairs with the berth, the hull's outer face meets Q but X is a wall.
    set_hatch(true);
    publish(&with(rotated(), hull(Some((Q, WEST, 0)))), false);
    let tokens = power_tokens();
    step(10);
    assert!((moles(I) - 100.0).abs() < 1e-3 && moles(Q) < 1e-3, "an intact hull holds");
    // A breach while docked: X leaves the footprint and I's east face meets Q.
    let (rev, _) = publish(&with(rotated(), breach(Some((Q, WEST, 0)))), false);
    step(20);
    assert!(moles(Q) > 1.0, "the breach opens I to its neighbour: {}", moles(Q));
    assert!((moles(I) + moles(Q) - 100.0).abs() < 1e-2, "the gas goes to the neighbour, nowhere else");
    assert_eq!(power_tokens(), tokens, "the dock's other faces kept their pairs through the republish");
    // Repair while docked: the hull face again; I and Q stop exchanging.
    publish(&with(rotated(), hull(Some((Q, WEST, 0)))), false);
    assert!(!clear_ship_links(OWNER, rev), "a republish replaced that revision");
    let (a, b) = (moles(I), moles(Q));
    step(20);
    assert!((moles(I) - a).abs() < 1e-3 && (moles(Q) - b).abs() < 1e-3, "repaired: sealed");
    assert_eq!(power_tokens(), tokens);
    assert_eq!(power_region(rig.ship_wire), power_region(rig.berth_wire));
    // Detached (outside a dock, every unpaired face exposed): the intact hull holds.
    publish(&with(sealed(), hull(None)), true);
    assert_eq!(owner_pairs(), 0);
    let held = moles(I);
    step(10);
    assert!((moles(I) - held).abs() < 1e-3, "detached, an intact hull holds");
    // A breach while detached vents I to vacuum.
    publish(&with(sealed(), breach(None)), true);
    step(20);
    assert!(moles(I) < 0.5 * held, "the breach vents: {held} -> {}", moles(I));
    // Repair: sealed again.
    let (rev, _) = publish(&with(sealed(), hull(None)), true);
    let left = moles(I);
    step(20);
    assert!((moles(I) - left).abs() < 1e-3, "repaired: no more venting");
    assert!(clear_ship_links(OWNER, rev));
}

/// Mismatched circuits across a live dock (`local_grids.md`, delivery item 4): ends that face each
/// other across the rotated berth but do not fit pair nothing and carry nothing, while the dock
/// itself stands. Pipes: the same family on two piping layers. Power: the ship's wire against the
/// berth's shore socket (a wire meets only a wire, a contact only a contact), and the berth's wire
/// turned off the seam. The ship stays its own network and the vacated home berth carries none of it.
#[test]
fn mismatched_circuits_across_a_live_dock_pair_nothing_and_carry_nothing() {
    let rig = build();
    let ports = place(&[
        port_end(S, DN, 1, REGULAR, 70.0, 100.0),
        port_end(P, DW, 3, REGULAR, 70.0, 0.0),
    ]);
    let (ship, berth) = (ports[0], ports[1]);
    // The ship's plug gone and the berth's wire turned north-south: no end on either side fits.
    power_binds::unbind(rig.plug).unwrap();
    power_binds::bind_cable(rig.berth_wire, shape(P, 1, 2, 0)).unwrap();
    set_hatch(true);
    let (rev, _) = publish(&rotated(), false);
    assert!(rev > 0, "the dock itself is accepted");
    assert_eq!(peers().0, Some((index(P), Face::West)), "the faces are paired");
    assert_eq!(pipe_state().0, 0, "the same family on two layers does not pair");
    assert_ne!(region(ship), region(berth));
    assert_eq!(owner_pairs(), 0, "a wire never pairs with a shore socket, nor a wire that leaves the face");
    assert_ne!(power_region(rig.ship_wire), power_region(rig.berth_socket));
    assert_ne!(power_region(rig.ship_wire), power_region(rig.berth_wire));
    assert_eq!(deliver(rig.berth_socket, rig.ship_wire, 500.0), 0.0, "no load reaches the ship through the socket");
    assert_eq!(deliver(rig.berth_wire, rig.ship_wire, 500.0), 0.0, "nor through the turned wire");
    assert_eq!(deliver(rig.home_wire, rig.ship_wire, 500.0), 0.0, "nor from the vacated home berth");
    step(10);
    assert!((pipe_totals(&[ship]).0 - 100.0).abs() < 1e-6, "the ship's pipe keeps its gas");
    assert!(pipe_totals(&[berth]).0.abs() < 1e-6, "the berth's pipe gets none");
    // Fit the berth's end to the ship's layer: the same dock now pairs it, so the refusal was the mismatch.
    // (DM re-registers the port with its new socket; the dock re-evaluates its cell.)
    pipe_binds::upsert(berth, 70.0, P, Socket { dirs: DW, layer: 1, family: REGULAR }.pack()).unwrap();
    pipe_binds::commit().unwrap();
    assert_eq!(pipe_state().0, 1, "a fitted end pairs across the same dock");
    assert_eq!(region(ship), region(berth));
    publish(&sealed(), true);
    assert_eq!(pipe_state().0, 0, "and splits on undock");
}
