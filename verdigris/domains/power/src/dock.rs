//! Docked power (`doc/rewrite/proposals/local_grids.md`, "Dock transaction
//! and services", Wires).
//!
//! A resident deck keeps its cables at their stored cells, so ordinary
//! cable reach is computed in stored coordinates: at a foreign berth a hull
//! wire would still reach the backing cell behind its own hull, and never the
//! station cell it physically touches. A dock therefore does two things to
//! the existing power graph ([`vg_core::network::NetworkHost`]), and nothing
//! else:
//!
//! - **Cuts.** Every face the field connection seals or pairs is an
//!   ownership boundary in stored coordinates; [`cut_pairs`] lists the cell
//!   pairs whose geometric connection must not hold across it, diagonals
//!   included (a diagonal is cut only when both of its orthogonal paths
//!   cross the boundary, the rule rays use for wall corners).
//! - **Pairs.** [`match_ends`] pairs the cable ends that meet across each
//!   paired face (a wire running to the face on both sides, or a shore plug
//!   and its socket): one explicit edge each, removed exactly once.
//!
//! Cells here are power's packed turf keys ([`pack`]), 1-based like DM's.

use vg_core::grid::Face;

use crate::components::Cable;

const XY_BITS: u32 = 10;
const XY_MASK: u32 = (1 << XY_BITS) - 1;

/// A turf as power keys it: `z << 20 | y << 10 | x` (x, y below 1024).
#[must_use]
pub const fn pack(x: u32, y: u32, z: u32) -> u32 {
    (z << (2 * XY_BITS)) | ((y & XY_MASK) << XY_BITS) | (x & XY_MASK)
}

/// `(x, y, z)` of a packed turf.
#[must_use]
pub const fn unpack(p: u32) -> (u32, u32, u32) {
    (p & XY_MASK, (p >> XY_BITS) & XY_MASK, p >> (2 * XY_BITS))
}

/// The packed turf one planar step across `face` (`None` off the 1..=1023
/// plane or for a vertical face).
#[must_use]
pub fn planar_step(p: u32, face: Face) -> Option<u32> {
    let (x, y, z) = unpack(p);
    let (x, y) = match face {
        Face::North => (x, y + 1),
        Face::South => (x, y.checked_sub(1)?),
        Face::East => (x + 1, y),
        Face::West => (x.checked_sub(1)?, y),
        Face::Up | Face::Down => return None,
    };
    ((1..=XY_MASK).contains(&x) && (1..=XY_MASK).contains(&y)).then(|| pack(x, y, z))
}

const fn key(a: u32, b: u32) -> (u32, u32) {
    if a <= b { (a, b) } else { (b, a) }
}

/// The perpendicular planar faces of a planar face.
const fn sides(face: Face) -> [Face; 2] {
    match face {
        Face::North | Face::South | Face::Up | Face::Down => [Face::East, Face::West],
        Face::East | Face::West => [Face::North, Face::South],
    }
}

/// The cell pairs a boundary made of `faces` (each a packed cell and the
/// planar face of it on the boundary) cuts: every face's own pair, and each
/// diagonal next to it whose two orthogonal paths both cross a cut face.
/// Sorted, normalized (`a <= b`), without duplicates.
#[must_use]
pub fn cut_pairs(faces: &[(u32, Face)]) -> Vec<(u32, u32)> {
    let mut barrier: Vec<(u32, u32)> = faces
        .iter()
        .filter_map(|&(c, f)| planar_step(c, f).map(|n| key(c, n)))
        .collect();
    barrier.sort_unstable();
    barrier.dedup();
    let crosses = |a: u32, b: u32| barrier.binary_search(&key(a, b)).is_ok();
    let mut out = barrier.clone();
    for &(c, f) in faces {
        let Some(n) = planar_step(c, f) else {
            continue;
        };
        for s in sides(f) {
            // The two diagonals across this face that lean towards `s`.
            let candidates = [
                (c, planar_step(n, s), Some(n), planar_step(c, s)),
                (n, planar_step(c, s), Some(c), planar_step(n, s)),
            ];
            for (a, b, via1, via2) in candidates {
                let (Some(b), Some(m1), Some(m2)) = (b, via1, via2) else {
                    continue;
                };
                let first = crosses(a, m1) || crosses(m1, b);
                let second = crosses(a, m2) || crosses(m2, b);
                if first && second {
                    out.push(key(a, b));
                }
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Whether `cable` runs to `face` of its cell (one of its ends is that
/// direction).
#[must_use]
pub fn runs_to(cable: &Cable, face: Face) -> bool {
    let bit = face.bit();
    cable.d1 == bit || cable.d2 == bit
}

/// A shore contact: an ender knot (no first direction) with a link id.
#[must_use]
pub const fn is_contact(cable: &Cable) -> bool {
    cable.d1 == 0 && cable.link != 0
}

/// Whether cable `a` on the near cell (its face `near_face`) and cable `b`
/// on the far cell (its face `far_face`) meet across one paired face: two
/// shore contacts, or two wires each running to its own face. The one rule
/// [`match_ends`] pairs by and a re-evaluation keeps a pair by (a rebound,
/// rotated or replaced end that no longer meets is split).
#[must_use]
pub fn meets(near_face: Face, a: &Cable, far_face: Face, b: &Cable) -> bool {
    if is_contact(a) || is_contact(b) {
        return is_contact(a) && is_contact(b);
    }
    runs_to(a, near_face) && runs_to(b, far_face)
}

/// The cable ends that meet across one paired face: `near` are the cables
/// on the near cell (its face `near_face`), `far` those on the far cell
/// (its face `far_face`). A wire running to its face pairs with a wire
/// running to the other face; a shore contact pairs only with a shore
/// contact ([`meets`]).
/// Each end pairs at most once, first come first served in the order given.
#[must_use]
pub fn match_ends<T: Copy>(
    near_face: Face,
    near: &[(T, &Cable)],
    far_face: Face,
    far: &[(T, &Cable)],
) -> Vec<(T, T)> {
    let mut used = vec![false; far.len()];
    let mut out = Vec::new();
    for &(a, ca) in near {
        if !is_contact(ca) && !runs_to(ca, near_face) {
            continue;
        }
        let found = far
            .iter()
            .enumerate()
            .position(|(i, &(_, cb))| !used[i] && meets(near_face, ca, far_face, cb));
        if let Some(i) = found {
            used[i] = true;
            out.push((a, far[i].0));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: u32, y: u32) -> u32 {
        pack(x, y, 1)
    }

    #[test]
    fn a_straight_hull_cuts_its_faces_and_the_diagonals_across_them() {
        // A hull row at y = 5 sealed on its north faces, x = 4..=6.
        let faces: Vec<_> = (4..=6).map(|x| (at(x, 5), Face::North)).collect();
        let cuts = cut_pairs(&faces);
        for x in 4..=6 {
            assert!(cuts.contains(&key(at(x, 5), at(x, 6))), "orthogonal at {x}");
        }
        // Inside the span both orthogonal paths cross: cut.
        assert!(cuts.contains(&key(at(4, 5), at(5, 6))));
        assert!(cuts.contains(&key(at(6, 5), at(5, 6))));
        // At the span's end one path goes round the open neighbour: kept.
        assert!(!cuts.contains(&key(at(6, 5), at(7, 6))));
        assert!(!cuts.contains(&key(at(3, 5), at(4, 6))));
        // Pairs along the hull are untouched.
        assert!(!cuts.contains(&key(at(4, 5), at(5, 5))));
        assert!(!cuts.contains(&key(at(4, 6), at(5, 6))));
    }

    #[test]
    fn a_convex_corner_cuts_the_corner_diagonal_but_not_the_outside_one() {
        // The ship's north-east corner cell (5, 5) is sealed north and east.
        let corner = at(5, 5);
        let cuts = cut_pairs(&[(corner, Face::North), (corner, Face::East)]);
        assert!(cuts.contains(&key(corner, at(6, 6))), "inside to the outer corner");
        assert!(
            !cuts.contains(&key(at(6, 5), at(5, 6))),
            "both outside: the path round the corner stays outside"
        );
    }

    #[test]
    fn ends_pair_by_their_own_faces_and_contacts_pair_with_contacts() {
        let wire = |d1, d2| Cable { d1, d2, link: 0, reach: Vec::new() };
        let contact = Cable { d1: 0, d2: 2, link: 9, reach: Vec::new() };
        let north = wire(1, 2); // runs north (and south)
        let west = wire(4, 8); // runs east-west
        let stub = wire(0, 4); // a knot running east only
        let near = [(1, &north), (2, &contact)];
        let far = [(10, &stub), (11, &west), (12, &contact)];
        // Ship north meets station west: the north wire pairs with a wire
        // running west, the contact with the contact; the east stub stays.
        assert_eq!(match_ends(Face::North, &near, Face::West, &far), vec![(1, 11), (2, 12)]);
        // Nothing runs south on the far side: only the contacts pair.
        assert_eq!(match_ends(Face::North, &near, Face::South, &far), vec![(2, 12)]);
    }
}
