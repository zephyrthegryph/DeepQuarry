//! Docked power on the real power graph (`NetworkHost<Cables>`): a resident
//! ship's hull wire loses its stored-coordinate backing neighbour and gains
//! one temporary pair with the station wire it physically meets, across a
//! rotated face (ship north on station west); undock, abort and deletion
//! remove that pair exactly once.

use vg_core::entity::EntityId;
use vg_core::grid::{Dir, Face};
use vg_core::network::NetworkHost;
use vg_power::dock::{cut_pairs, match_ends, pack, planar_step};
use vg_power::kind::{Cables, PowerNode};
use vg_power::Cable;

const SHIP: u32 = 7;

/// A cable at `p` running `d1`-`d2`, with its planar reach as `vg-ffi`
/// computes it (a diagonal also reaches its two orthogonal neighbours).
fn wire(p: u32, d1: u8, d2: u8, link: u32) -> Cable {
    let mut reach = Vec::new();
    for dir in [d1, d2].into_iter().filter(|&d| d != 0) {
        let faces: Vec<Face> = Dir(dir).faces().collect();
        let mut at = Some(p);
        for &f in &faces {
            at = at.and_then(|c| planar_step(c, f));
        }
        if let Some(t) = at {
            reach.push((t, Dir(dir).reverse().0));
        }
        if Dir(dir).is_diagonal() {
            for f in faces {
                if let Some(t) = planar_step(p, f) {
                    reach.push((t, dir ^ (f.bit() | f.opposite().bit())));
                }
            }
        }
    }
    Cable { d1, d2, link, reach }
}

fn e(i: u32) -> EntityId {
    EntityId::from_bits(i).unwrap()
}

struct Rig {
    host: NetworkHost<Cables>,
}

impl Rig {
    fn bind(&mut self, entity: EntityId, p: u32, cable: Cable) {
        self.host.bind_node(entity, p, 0, PowerNode::Cable(cable)).unwrap();
    }

    fn same(&mut self, a: EntityId, b: EntityId) -> bool {
        self.host.commit();
        self.host.region_of(a) == self.host.region_of(b)
    }

    /// What the dock transaction does to power: cut every boundary face's
    /// stored-coordinate reach, pair the ends across each paired face.
    fn dock(&mut self, boundary: &[(u32, Face)], links: &[(u32, Face, u32, Face)]) -> usize {
        self.host.set_cuts(SHIP, &cut_pairs(boundary));
        let mut paired = 0;
        for &(near, nf, far, ff) in links {
            let ends = |c| -> Vec<(EntityId, Cable)> {
                self.host
                    .occupants(c)
                    .iter()
                    .filter_map(|&x| match self.host.node_data(x) {
                        Some(PowerNode::Cable(cable)) => Some((x, cable.clone())),
                        _ => None,
                    })
                    .collect()
            };
            let (n, f) = (ends(near), ends(far));
            let n: Vec<_> = n.iter().map(|(x, c)| (*x, c)).collect();
            let f: Vec<_> = f.iter().map(|(x, c)| (*x, c)).collect();
            for (a, b) in match_ends(nf, &n, ff, &f) {
                assert!(self.host.pair(SHIP, a, b).is_some());
                paired += 1;
            }
        }
        paired
    }

    fn undock(&mut self) -> usize {
        let n = self.host.unpair_owner(SHIP);
        self.host.set_cuts(SHIP, &[]);
        n
    }
}

/// Ship hull wire at (5, 5) runs north into its stored backing cell (5, 6);
/// the station berth wire at (20, 30) runs west. Ship north meets station
/// west.
fn rig() -> (Rig, [EntityId; 6], [u32; 4]) {
    let hull = pack(5, 5, 1);
    let backing = pack(5, 6, 1);
    let berth = pack(20, 30, 1);
    let berth_backing = pack(19, 30, 1);
    let mut r = Rig {
        host: NetworkHost::new(),
    };
    let ids = [e(1), e(2), e(3), e(4), e(5), e(6)];
    let [h, b, s, sb, diag, bd] = ids;
    r.bind(h, hull, wire(hull, Dir::NORTH.0, Dir::EAST.0, 0));
    r.bind(b, backing, wire(backing, Dir::SOUTH.0, Dir::NORTH.0, 0));
    r.bind(s, berth, wire(berth, 0, Dir::WEST.0, 0));
    r.bind(sb, berth_backing, wire(berth_backing, Dir::EAST.0, Dir::WEST.0, 0));
    // A ship wire one cell east of the hull running west (to the hull wire)
    // and north-west: a diagonal into a backing knot running south-east,
    // which also must not survive the dock.
    let east = pack(6, 5, 1);
    let nw = Dir::NORTH.0 | Dir::WEST.0;
    r.bind(diag, east, wire(east, Dir::WEST.0, nw, 0));
    r.bind(bd, backing, wire(backing, 0, Dir::SOUTH.0 | Dir::EAST.0, 0));
    (r, ids, [hull, backing, berth, berth_backing])
}

#[test]
fn a_rotated_dock_moves_the_hull_wire_from_its_backing_to_the_station_and_back() {
    let (mut r, [h, b, s, sb, diag, bd], [hull, backing, berth, berth_backing]) = rig();
    assert!(r.same(h, b), "at home the stored neighbour is the physical one");
    assert!(r.same(diag, bd), "the diagonal reaches the backing cell");
    assert!(r.same(s, sb));
    assert!(!r.same(h, s));
    let boundary = [
        (hull, Face::North),
        (pack(6, 5, 1), Face::North),
        (backing, Face::South),
        (berth, Face::West),
        (berth_backing, Face::East),
    ];
    assert_eq!(r.dock(&boundary, &[(hull, Face::North, berth, Face::West)]), 1);
    assert!(r.same(h, s), "one temporary pair across the rotated face");
    assert!(!r.same(h, b), "the backing neighbour is cut");
    assert!(!r.same(diag, bd), "and so is the diagonal into it");
    assert!(r.same(diag, h), "the ship's own wires stay joined");
    assert!(!r.same(s, sb), "the station's displaced neighbour is cut too");
    // A rebind (a cable updated in place) keeps the pair.
    r.bind(h, hull, wire(hull, Dir::NORTH.0, Dir::EAST.0, 0));
    assert!(r.same(h, s));
    assert!(!r.same(h, b));
    // Undock: the pair goes exactly once and the stored topology returns.
    assert_eq!(r.undock(), 1);
    assert_eq!(r.host.unpair_owner(SHIP), 0, "a second undock finds nothing");
    assert!(r.same(h, b));
    assert!(r.same(diag, bd));
    assert!(r.same(s, sb));
    assert!(!r.same(h, s), "no residual connection");
    assert!(r.host.pairs().is_empty());
}

#[test]
fn deleting_an_end_drops_its_pair_once_and_an_abort_finds_nothing() {
    let (mut r, [h, _b, s, _sb, _diag, _bd], [hull, _backing, berth, _]) = rig();
    assert_eq!(
        r.dock(&[(hull, Face::North)], &[(hull, Face::North, berth, Face::West)]),
        1
    );
    let token = r.host.pairs()[0].0;
    assert!(r.same(h, s));
    r.host.unbind_node(s);
    r.host.commit();
    assert!(r.host.pairs().is_empty(), "a deleted end takes its pair with it");
    assert!(!r.host.unpair(token), "the abort that follows removes nothing");
    assert_eq!(r.undock(), 0);
    // A new berth wire on the same cell is not paired by the old dock.
    r.bind(s, berth, wire(berth, 0, Dir::WEST.0, 0));
    assert!(!r.same(h, s));
}

#[test]
fn a_cut_lifted_by_one_owner_holds_while_another_owner_still_cuts_it() {
    let (mut r, [h, b, ..], [hull, ..]) = rig();
    r.host.set_cuts(SHIP, &cut_pairs(&[(hull, Face::North)]));
    r.host.set_cuts(SHIP + 1, &cut_pairs(&[(hull, Face::North)]));
    assert!(!r.same(h, b));
    r.host.set_cuts(SHIP, &[]);
    assert!(!r.same(h, b), "still cut by the other owner");
    r.host.set_cuts(SHIP + 1, &[]);
    assert!(r.same(h, b), "lifted: only the changed pair is recomputed and rejoins");
}
