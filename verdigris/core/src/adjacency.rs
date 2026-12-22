//! The tracked neighbour index behind DM's `adjacency(KIND, dirs =, ...)`
//! declaration (`doc/rewrite/final_api.html` section 6, "Lifecycle forms",
//! form 4).
//!
//! An adjacency member is a handle (DM's small integer for an atom) placed on
//! a cell `(x, y, z)` under a *kind* (walls, tables, cables, ...): members of
//! one kind see each other. The index answers "who of kind K is on the cells
//! around this one" and, on every change, *which members' neighbour sets
//! changed*: placing a member changes its own set and the set of every
//! neighbour that now sees it; removing one changes the sets of the
//! neighbours that saw it. DM recomputes exactly those members (their
//! `connects =` check and `into =` var), so a wall built in a corridor updates
//! the walls around it and nothing else.
//!
//! Directions are BYOND's: `NORTH = 1`, `SOUTH = 2`, `EAST = 4`, `WEST = 8`,
//! the diagonals their ORs, `UP = 16`, `DOWN = 32`. A member's `dirs` mask
//! says which faces it looks on: [`DIRS_CARDINAL`], plus [`DIR_DIAGONALS`]
//! for the four corners, plus the vertical bits. The result for one member
//! is a *junction mask*: the cardinal and vertical bits as BYOND writes them,
//! and the corners at [`JUNCTION_NE`] .. [`JUNCTION_SW`] (a BYOND corner is
//! two cardinal bits, so it cannot be a bit of its own).
//!
//! No globals: an [`AdjacencyIndex`] is owned by its caller (the FFI keeps one
//! per world, reset with it).

use std::collections::HashMap;

/// A member handle: DM's index for the atom.
pub type Handle = u32;

pub const NORTH: u8 = 1;
pub const SOUTH: u8 = 2;
pub const EAST: u8 = 4;
pub const WEST: u8 = 8;
pub const UP: u8 = 16;
pub const DOWN: u8 = 32;
/// The four cardinal faces.
pub const DIRS_CARDINAL: u32 = 0x0F;
/// `dirs` bit asking for the four corners as well.
pub const DIR_DIAGONALS: u32 = 0x40;

/// Junction bits of the four corners (the cardinal and vertical faces use
/// their BYOND bits).
pub const JUNCTION_NE: u32 = 1 << 6;
pub const JUNCTION_NW: u32 = 1 << 7;
pub const JUNCTION_SE: u32 = 1 << 8;
pub const JUNCTION_SW: u32 = 1 << 9;

/// One looked-at neighbour position: the offset and its junction bit.
#[derive(Clone, Copy, Debug)]
struct Step {
    dx: i32,
    dy: i32,
    dz: i32,
    bit: u32,
}

const CARDINAL_STEPS: [Step; 4] = [
    Step {
        dx: 0,
        dy: 1,
        dz: 0,
        bit: NORTH as u32,
    },
    Step {
        dx: 0,
        dy: -1,
        dz: 0,
        bit: SOUTH as u32,
    },
    Step {
        dx: 1,
        dy: 0,
        dz: 0,
        bit: EAST as u32,
    },
    Step {
        dx: -1,
        dy: 0,
        dz: 0,
        bit: WEST as u32,
    },
];
const DIAGONAL_STEPS: [Step; 4] = [
    Step {
        dx: 1,
        dy: 1,
        dz: 0,
        bit: JUNCTION_NE,
    },
    Step {
        dx: -1,
        dy: 1,
        dz: 0,
        bit: JUNCTION_NW,
    },
    Step {
        dx: 1,
        dy: -1,
        dz: 0,
        bit: JUNCTION_SE,
    },
    Step {
        dx: -1,
        dy: -1,
        dz: 0,
        bit: JUNCTION_SW,
    },
];
const VERTICAL_STEPS: [Step; 2] = [
    Step {
        dx: 0,
        dy: 0,
        dz: 1,
        bit: UP as u32,
    },
    Step {
        dx: 0,
        dy: 0,
        dz: -1,
        bit: DOWN as u32,
    },
];

/// The opposite junction bit (what a neighbour at `bit` sees this member as).
#[must_use]
pub const fn opposite(bit: u32) -> u32 {
    match bit {
        1 => 2,
        2 => 1,
        4 => 8,
        8 => 4,
        16 => 32,
        32 => 16,
        JUNCTION_NE => JUNCTION_SW,
        JUNCTION_SW => JUNCTION_NE,
        JUNCTION_NW => JUNCTION_SE,
        JUNCTION_SE => JUNCTION_NW,
        _ => 0,
    }
}

fn steps(dirs: u32) -> impl Iterator<Item = Step> {
    let cardinal = CARDINAL_STEPS
        .into_iter()
        .filter(move |s| dirs & s.bit != 0);
    let diagonal = DIAGONAL_STEPS
        .into_iter()
        .filter(move |_| dirs & DIR_DIAGONALS != 0);
    let vertical = VERTICAL_STEPS
        .into_iter()
        .filter(move |s| dirs & s.bit != 0);
    cardinal.chain(diagonal).chain(vertical)
}

/// `(kind, x, y, z)`: one cell of one kind.
type CellKey = (u16, i32, i32, i32);

/// Where a member is: its kind, cell and the faces it looks on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Placed {
    kind: u16,
    x: i32,
    y: i32,
    z: i32,
    dirs: u32,
}

/// One neighbour seen from a member: the neighbour and the junction bit it is
/// on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen {
    pub handle: Handle,
    pub bit: u32,
}

/// Keep the reverse-facing mask in the spatial bucket itself. A placement
/// then needs one lookup per adjacent cell, even with stacked members.
#[derive(Clone, Copy, Debug)]
struct Resident {
    handle: Handle,
    dirs: u32,
}

#[derive(Debug)]
enum Residents {
    One(Resident),
    Many(Vec<Resident>),
}

impl Residents {
    fn members(&self) -> &[Resident] {
        match self {
            Self::One(member) => std::slice::from_ref(member),
            Self::Many(members) => members,
        }
    }

    fn push(&mut self, member: Resident) {
        match self {
            Self::One(first) => *self = Self::Many(vec![*first, member]),
            Self::Many(members) => members.push(member),
        }
    }

    fn remove(&mut self, handle: Handle) -> bool {
        match self {
            Self::One(only) => only.handle == handle,
            Self::Many(members) => {
                members.retain(|m| m.handle != handle);
                if members.len() == 1 {
                    *self = Self::One(members[0]);
                }
                false
            }
        }
    }
}

/// The index: per kind and cell, the members there.
#[derive(Default, Debug)]
pub struct AdjacencyIndex {
    cells: HashMap<CellKey, Residents>,
    /// `(kind, handle)` -> where it is. A handle may be a member of several kinds.
    placed: HashMap<(u16, Handle), Placed>,
}

/// Stable wire row. Resident order within a cell affects neighbour delivery.
pub type AdjacencyRow = (u16, Handle, i32, i32, i32, u32);

impl AdjacencyIndex {
    #[must_use]
    pub fn checkpoint(&self) -> Vec<AdjacencyRow> {
        let mut cells: Vec<_> = self.cells.iter().collect();
        cells.sort_unstable_by_key(|(key, _)| **key);
        let mut rows = Vec::with_capacity(self.len());
        for (&(kind, x, y, z), residents) in cells {
            for member in residents.members() {
                rows.push((kind, member.handle, x, y, z, member.dirs));
            }
        }
        rows
    }

    /// Build both indexes without emitting changes or invoking neighbours.
    pub fn from_checkpoint(rows: &[AdjacencyRow]) -> Result<Self, &'static str> {
        let mut index = Self::new();
        for &(kind, handle, x, y, z, dirs) in rows {
            if index.placed.insert((kind, handle), Placed { kind, x, y, z, dirs }).is_some() {
                return Err("duplicate native adjacency member");
            }
            let member = Resident { handle, dirs };
            index.cells.entry((kind, x, y, z))
                .and_modify(|residents| residents.push(member))
                .or_insert(Residents::One(member));
        }
        Ok(index)
    }

    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Members placed (all kinds).
    #[must_use]
    pub fn len(&self) -> usize {
        self.placed.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.placed.is_empty()
    }

    /// Drops everything (a new round).
    pub fn clear(&mut self) {
        self.cells.clear();
        self.placed.clear();
    }

    /// The members of `kind` around `(x, y, z)` on the faces `dirs` asks for,
    /// excluding `except`.
    #[must_use]
    pub fn neighbours(
        &self,
        kind: u16,
        x: i32,
        y: i32,
        z: i32,
        dirs: u32,
        except: Option<Handle>,
    ) -> Vec<Seen> {
        let mut out = Vec::new();
        self.visit(
            Placed {
                kind,
                x,
                y,
                z,
                dirs,
            },
            except,
            |member| out.push(member),
        );
        out
    }

    fn visit(&self, at: Placed, except: Option<Handle>, mut emit: impl FnMut(Seen)) {
        for s in steps(at.dirs) {
            let key = (at.kind, at.x + s.dx, at.y + s.dy, at.z + s.dz);
            if let Some(cell) = self.cells.get(&key) {
                for resident in cell.members() {
                    if Some(resident.handle) != except {
                        emit(Seen {
                            handle: resident.handle,
                            bit: s.bit,
                        });
                    }
                }
            }
        }
    }

    /// Stream a member's neighbours directly to a consumer in junction
    /// order, avoiding an intermediate list of records for host bindings.
    pub fn visit_seen(&self, kind: u16, handle: Handle, emit: impl FnMut(Seen)) {
        if let Some(at) = self.placed.get(&(kind, handle)) {
            self.visit(*at, Some(handle), emit);
        }
    }

    /// Places `handle` (moving it if it was placed elsewhere). Returns every
    /// member whose neighbour set changed: the member itself first, then the
    /// neighbours at the old and the new place, each once.
    pub fn place(
        &mut self,
        kind: u16,
        handle: Handle,
        x: i32,
        y: i32,
        z: i32,
        dirs: u32,
    ) -> Vec<Handle> {
        let previous = self.placed.get(&(kind, handle)).copied();
        if previous.is_some_and(|old| old.x == x && old.y == y && old.z == z && old.dirs == dirs) {
            return Vec::new();
        }
        let mut changed = Vec::with_capacity(5);
        changed.push(handle);
        if let Some(old) = previous {
            self.unlink(kind, handle, old, &mut changed);
        }
        let at = Placed {
            kind,
            x,
            y,
            z,
            dirs,
        };
        let member = Resident { handle, dirs };
        self.cells
            .entry((kind, x, y, z))
            .and_modify(|residents| residents.push(member))
            .or_insert(Residents::One(member));
        self.placed.insert((kind, handle), at);
        self.watchers(kind, at, &mut changed);
        changed
    }

    /// Removes `handle` from `kind`. Returns the neighbours whose set changed
    /// (not the member itself).
    pub fn remove(&mut self, kind: u16, handle: Handle) -> Vec<Handle> {
        let mut changed = Vec::new();
        if let Some(old) = self.placed.get(&(kind, handle)).copied() {
            self.unlink(kind, handle, old, &mut changed);
        }
        changed
    }

    /// The junction mask of `handle` in `kind` now (its neighbours on its own
    /// faces), and who they are.
    #[must_use]
    pub fn junction(&self, kind: u16, handle: Handle) -> (u32, Vec<Seen>) {
        let mut seen = Vec::new();
        self.visit_seen(kind, handle, |member| seen.push(member));
        let mask = seen.iter().fold(0, |m, s| m | s.bit);
        (mask, seen)
    }

    fn unlink(&mut self, kind: u16, handle: Handle, old: Placed, changed: &mut Vec<Handle>) {
        if let Some(list) = self.cells.get_mut(&(kind, old.x, old.y, old.z)) {
            if list.remove(handle) {
                self.cells.remove(&(kind, old.x, old.y, old.z));
            }
        }
        self.placed.remove(&(kind, handle));
        self.watchers(kind, old, changed);
    }

    /// The members of `kind` whose faces include the cell of `at`: they see a
    /// member there. A member looks on its own `dirs`, so the reverse look is
    /// done over every face and filtered by the neighbour's mask.
    fn watchers(&self, kind: u16, at: Placed, out: &mut Vec<Handle>) {
        let all = DIRS_CARDINAL | DIR_DIAGONALS | u32::from(UP) | u32::from(DOWN);
        for s in steps(all) {
            let Some(list) = self
                .cells
                .get(&(kind, at.x + s.dx, at.y + s.dy, at.z + s.dz))
            else {
                continue;
            };
            let back = opposite(s.bit);
            let required = if back >= JUNCTION_NE {
                DIR_DIAGONALS
            } else {
                back
            };
            for member in list.members() {
                if member.dirs & required != 0 && !out.contains(&member.handle) {
                    out.push(member.handle);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checkpoint_preserves_stacks_and_rejects_duplicate_handles() {
        let mut idx = AdjacencyIndex::new();
        for h in [9, 5, 6] {
            idx.place(1, h, 1, 0, 1, u32::from(WEST));
        }
        idx.place(1, 2, 0, 0, 1, DIRS_CARDINAL);
        idx.place(2, 2, 0, 0, 2, DIRS_CARDINAL);
        let mut rows = idx.checkpoint();
        let mut copy = AdjacencyIndex::from_checkpoint(&rows).unwrap();
        assert_eq!(copy.checkpoint(), rows);
        assert_eq!(copy.junction(1, 2), idx.junction(1, 2));
        assert_eq!(copy.remove(1, 5), idx.remove(1, 5));
        rows.push(rows[0]);
        assert!(AdjacencyIndex::from_checkpoint(&rows).is_err());
    }

    #[test]
    fn stacked_members_keep_order_and_replace_their_reverse_masks() {
        let mut idx = AdjacencyIndex::new();
        for h in [3, 1, 5] {
            idx.place(1, h, 1, 0, 1, u32::from(WEST));
        }
        assert_eq!(idx.place(1, 2, 0, 0, 1, DIRS_CARDINAL), [2, 3, 1, 5]);
        assert_eq!(idx.place(1, 1, 1, 0, 1, u32::from(EAST)), [1, 2]);
        assert_eq!(idx.remove(1, 2), [3, 5]);
        idx.remove(1, 3);
        idx.remove(1, 5);
        assert_eq!(idx.place(1, 4, 2, 0, 1, DIRS_CARDINAL), [4, 1]);
        assert_eq!(idx.remove(1, 1), [4]);
        assert_eq!(idx.junction(1, 4), (0, Vec::new()));
    }

    #[test]
    fn a_row_of_three_connects_east_west() {
        let mut idx = AdjacencyIndex::new();
        assert_eq!(idx.place(1, 10, 5, 5, 1, DIRS_CARDINAL), vec![10]);
        assert_eq!(idx.place(1, 11, 6, 5, 1, DIRS_CARDINAL), vec![11, 10]);
        assert_eq!(idx.place(1, 12, 7, 5, 1, DIRS_CARDINAL), vec![12, 11]);
        assert_eq!(idx.junction(1, 11).0, u32::from(EAST | WEST));
        assert_eq!(idx.junction(1, 10).0, u32::from(EAST));
        assert_eq!(idx.junction(1, 12).0, u32::from(WEST));
    }

    #[test]
    fn removing_updates_only_the_neighbours() {
        let mut idx = AdjacencyIndex::new();
        idx.place(1, 1, 0, 0, 1, DIRS_CARDINAL);
        idx.place(1, 2, 1, 0, 1, DIRS_CARDINAL);
        idx.place(1, 3, 5, 5, 1, DIRS_CARDINAL);
        assert_eq!(idx.remove(1, 2), vec![1]);
        assert_eq!(idx.junction(1, 1).0, 0);
        assert!(
            idx.remove(1, 2).is_empty(),
            "a second remove changes nothing"
        );
    }

    #[test]
    fn kinds_do_not_see_each_other() {
        let mut idx = AdjacencyIndex::new();
        idx.place(1, 1, 0, 0, 1, DIRS_CARDINAL);
        idx.place(2, 2, 1, 0, 1, DIRS_CARDINAL);
        assert_eq!(idx.junction(1, 1).0, 0);
        assert_eq!(idx.junction(2, 2).0, 0);
    }

    #[test]
    fn a_move_updates_old_and_new_neighbours() {
        let mut idx = AdjacencyIndex::new();
        idx.place(1, 1, 0, 0, 1, DIRS_CARDINAL);
        idx.place(1, 2, 1, 0, 1, DIRS_CARDINAL);
        idx.place(1, 3, 3, 0, 1, DIRS_CARDINAL);
        let changed = idx.place(1, 2, 2, 0, 1, DIRS_CARDINAL);
        assert_eq!(changed, vec![2, 1, 3]);
        assert_eq!(idx.junction(1, 1).0, 0);
        assert_eq!(idx.junction(1, 3).0, u32::from(WEST));
        assert!(
            idx.place(1, 2, 2, 0, 1, DIRS_CARDINAL).is_empty(),
            "placing where it is changes nothing"
        );
    }

    #[test]
    fn diagonals_and_vertical_use_their_own_bits() {
        let mut idx = AdjacencyIndex::new();
        let all = DIRS_CARDINAL | DIR_DIAGONALS | u32::from(UP) | u32::from(DOWN);
        idx.place(1, 1, 0, 0, 1, all);
        idx.place(1, 2, 1, 1, 1, all);
        idx.place(1, 3, 0, 0, 2, all);
        let (mask, _) = idx.junction(1, 1);
        assert_eq!(mask, JUNCTION_NE | u32::from(UP));
        assert_eq!(idx.junction(1, 2).0, JUNCTION_SW);
        assert_eq!(idx.junction(1, 3).0, u32::from(DOWN));
    }

    #[test]
    fn a_member_that_does_not_look_on_a_face_is_not_told() {
        let mut idx = AdjacencyIndex::new();
        idx.place(1, 1, 0, 0, 1, u32::from(NORTH));
        assert_eq!(
            idx.place(1, 2, 1, 0, 1, DIRS_CARDINAL),
            vec![2],
            "1 looks only north"
        );
        assert_eq!(idx.junction(1, 2).0, u32::from(WEST));
        assert_eq!(idx.junction(1, 1).0, 0);
    }
}
