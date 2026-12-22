//! Docked pipes (`doc/rewrite/proposals/local_grids.md`, "Dock transaction
//! and services", Pipes).
//!
//! A pipe port's placement is registered with the port itself, by its one
//! writer: DM passes the port's turf and its [`Socket`] when it upserts the
//! port (`vg_pipe_upsert`), and the pipe network keeps them on the port's
//! node (its cell and its `kind`), so no second table can disagree with the
//! port. The dock transaction reads them to find the pipe ends on each
//! docked face ([`match_ends`]) and pairs the ends that fit with one
//! explicit edge each (`NetworkHost::pair`), independent of any door. An
//! end that faces the seam but meets a different family or layer is
//! refused on its own ([`Refusal`]); the rest of the dock goes on.
//!
//! The packing of a socket into a node's `kind`:
//!
//! | bits | holds |
//! |---|---|
//! | 0-3 | the planar directions the port opens to (DM's `NORTH`/`SOUTH`/`EAST`/`WEST`, which are [`Face::bit`]) |
//! | 4-6 | the piping layer (`piping_layer`, 1-5) |
//! | 7-12 | the pipe family (`connect_types`, six families) |
//! | 13 | opens `UP` (an upward pipe's vertical end) |
//! | 14 | opens `DOWN` (a downward pipe's vertical end) |
//! | 15 | placed: the port has a socket (`0`: an unplaced port, never a dock end) |
//!
//! A vertical end pairs across a vertical link (`Up` with the far cell's `Down`): a page over its page
//! one deck down on one backing level, which DM's own `GetAbove()`/`GetBelow()` pairing cannot see
//! (`doc/rewrite/proposals/continuous_space.md` step 4).

use vg_core::grid::Face;

const PLACED: u16 = 1 << 15;
const DIRS: u16 = 0xF;
const LAYER_SHIFT: u16 = 4;
const LAYER_MASK: u16 = 0x7;
const FAMILY_SHIFT: u16 = 7;
const FAMILY_MASK: u16 = 0x3F;
/// The packed bit of an `UP` end.
pub const OPENS_UP: u16 = 1 << 13;
/// The packed bit of a `DOWN` end.
pub const OPENS_DOWN: u16 = 1 << 14;

/// Where a pipe port opens and what it is: see the module docs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Socket {
    /// Directions the port opens to ([`Face::bit`] bits: the four planar ones, `UP` 16 and `DOWN` 32).
    pub dirs: u8,
    /// Piping layer.
    pub layer: u8,
    /// Pipe family bits (`connect_types`): two ends fit when they share one.
    pub family: u8,
}

/// Why two ends that face each other across a dock do not pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// No shared pipe family (supply against scrubbers, fuel against air).
    Family,
    /// Same family on different piping layers.
    Layer,
}

impl Socket {
    /// The socket packed into a node `kind` (bit 15 set).
    #[must_use]
    pub const fn pack(self) -> u16 {
        let up = if self.dirs & Face::Up.bit() != 0 { OPENS_UP } else { 0 };
        let down = if self.dirs & Face::Down.bit() != 0 { OPENS_DOWN } else { 0 };
        PLACED
            | (self.dirs as u16 & DIRS)
            | ((self.layer as u16 & LAYER_MASK) << LAYER_SHIFT)
            | ((self.family as u16 & FAMILY_MASK) << FAMILY_SHIFT)
            | up
            | down
    }

    /// The socket a node `kind` holds (`None`: an unplaced port).
    #[must_use]
    pub const fn unpack(kind: u16) -> Option<Self> {
        if kind & PLACED == 0 {
            return None;
        }
        let up = if kind & OPENS_UP != 0 { Face::Up.bit() } else { 0 };
        let down = if kind & OPENS_DOWN != 0 { Face::Down.bit() } else { 0 };
        Some(Self {
            dirs: (kind & DIRS) as u8 | up | down,
            layer: ((kind >> LAYER_SHIFT) & LAYER_MASK) as u8,
            family: ((kind >> FAMILY_SHIFT) & FAMILY_MASK) as u8,
        })
    }

    /// Whether the port opens to `face` of its cell.
    #[must_use]
    pub const fn opens_to(self, face: Face) -> bool {
        self.dirs & face.bit() != 0
    }

    /// Whether two ends fit: a shared family on the same layer.
    ///
    /// # Errors
    /// The first rule they break.
    pub const fn fits(self, other: Self) -> Result<(), Refusal> {
        if self.family & other.family == 0 {
            return Err(Refusal::Family);
        }
        if self.layer != other.layer {
            return Err(Refusal::Layer);
        }
        Ok(())
    }
}

/// Whether port `a` on the near cell (its face `near_face`) and port `b` on
/// the far cell (its face `far_face`) meet across one paired face: each opens
/// to its own face and they fit. The rule a re-evaluation keeps a pair by (a
/// re-registered, rotated or replaced end that no longer meets is split).
#[must_use]
pub const fn meets(near_face: Face, a: Socket, far_face: Face, b: Socket) -> bool {
    a.opens_to(near_face) && b.opens_to(far_face) && a.fits(b).is_ok()
}

/// The pipe ends that meet across one paired face: `near` are the ports on
/// the near cell (its face `near_face`), `far` those on the far cell (its
/// face `far_face`). Only ends that open to their own face take part. Each
/// end pairs at most once, the first fitting end in the order given; an end
/// left without a fitting partner while ends of the other side faced it is
/// refused with the rule its first facing candidate broke. Returns (pairs,
/// refusals as `(near end, far end it faced, why)`).
#[must_use]
pub fn match_ends<T: Copy>(
    near_face: Face,
    near: &[(T, Socket)],
    far_face: Face,
    far: &[(T, Socket)],
) -> (Vec<(T, T)>, Vec<(T, T, Refusal)>) {
    let mut used = vec![false; far.len()];
    let mut pairs = Vec::new();
    let mut refused = Vec::new();
    for &(a, sa) in near {
        if !sa.opens_to(near_face) {
            continue;
        }
        let mut first_refusal = None;
        let mut found = None;
        for (i, &(b, sb)) in far.iter().enumerate() {
            if used[i] || !sb.opens_to(far_face) {
                continue;
            }
            match sa.fits(sb) {
                Ok(()) => {
                    found = Some(i);
                    break;
                }
                Err(why) => {
                    first_refusal.get_or_insert((b, why));
                }
            }
        }
        if let Some(i) = found {
            used[i] = true;
            pairs.push((a, far[i].0));
        } else if let Some((b, why)) = first_refusal {
            refused.push((a, b, why));
        }
    }
    (pairs, refused)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUPPLY: u8 = 2;
    const SCRUBBER: u8 = 4;

    fn end(dirs: u8, layer: u8, family: u8) -> Socket {
        Socket { dirs, layer, family }
    }

    #[test]
    fn a_socket_round_trips_through_a_node_kind() {
        let s = end(1 | 2, 1, SUPPLY | 1);
        assert_eq!(Socket::unpack(s.pack()), Some(s));
        assert_eq!(Socket::unpack(0), None, "an unplaced port has no socket");
        assert_eq!(Socket::unpack(end(0, 0, 0).pack()), Some(end(0, 0, 0)), "placed, opening nowhere");
    }

    #[test]
    fn ends_pair_by_their_own_faces_family_and_layer() {
        let north_supply = end(1 | 2, 1, SUPPLY);
        let north_scrubber = end(1, 3, SCRUBBER);
        let west_supply = end(8 | 4, 1, SUPPLY);
        let west_supply_other_layer = end(8, 2, SUPPLY);
        let east_scrubber = end(4, 3, SCRUBBER);
        // Ship north meets station west.
        let near = [(1, north_supply), (2, north_scrubber)];
        let far = [(10, east_scrubber), (11, west_supply_other_layer), (12, west_supply)];
        let (pairs, refused) = match_ends(Face::North, &near, Face::West, &far);
        assert_eq!(pairs, vec![(1, 12)], "the supply ends pair, the other layer is passed over");
        // The scrubber end faced only supply ends: refused by family; the east scrubber faces away.
        assert_eq!(refused, vec![(2, 11, Refusal::Family)]);
        // Only a wrong layer faces it: refused by layer, nothing pairs.
        let (pairs, refused) = match_ends(Face::North, &[(1, north_supply)], Face::West, &[(11, west_supply_other_layer)]);
        assert!(pairs.is_empty());
        assert_eq!(refused, vec![(1, 11, Refusal::Layer)]);
        // Nothing faces the seam: neither pairs nor refusals.
        assert_eq!(match_ends(Face::North, &near, Face::South, &far), (vec![], vec![]));
    }
}
