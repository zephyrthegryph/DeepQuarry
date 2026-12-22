//! A seam window: the square of radius `r` about a cell, each local offset resolved to the real cell it stands for through the grid's links
//! ([`Grid::link`]). Inside one level with no connection near, offset (dx, dy) is the cell dx, dy away on the same level; across a published
//! connection (a dock, a continuous exterior page seam: `vg_set_seam_links`, `set_ship_links`) the offsets past the seam resolve to the linked
//! cells on the other level, and the displaced backing neighbours a connection seals are not reached through it. The window holds no seam table
//! of its own: it reads the grid's, the same set the fields step through (`doc/rewrite/proposals/continuous_space.md` step 4).
//!
//! Resolution is a breadth-first walk from the centre over the four planar faces, in a fixed order, so the result depends only on the grid. A
//! link whose far face is not the opposite of the near one (a rotated dock) is not a translation of the window and is not followed. A real cell
//! is given to the first offset that reaches it and to no other, so a walk over the window never visits a cell twice. An offset nothing reaches
//! (off the map, behind a sealed face only, a page that is not resident) is unresolved: the walks treat it as blocking and report nothing there.
//!
//! The sight walk ([`super::view`]), the corner layer's light reach ([`super::corners`]), EMP falloff ([`super::emp`]) and radiation rays
//! ([`super::radiation`]) use a window only when [`Grid::has_ports_near`] says a connection touches their square; otherwise they keep their
//! plain coordinate walk, so their cost with no seam near is unchanged.
use std::collections::{HashMap, HashSet};

use crate::grid::{CellId, Face, Grid};

/// An unresolved offset.
pub const UNRESOLVED: u32 = u32::MAX;

const PLANAR: [(Face, i64, i64); 4] = [(Face::North, 0, 1), (Face::South, 0, -1), (Face::East, 1, 0), (Face::West, -1, 0)];

/// A resolved square of offsets (reusable: [`SeamWindow::build`] refills it).
#[derive(Clone, Debug, Default)]
pub struct SeamWindow {
    r: i64,
    side: i64,
    cells: Vec<u32>,
    queue: Vec<usize>,
    taken: HashSet<u32>,
}

impl SeamWindow {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Resolves the square of radius `r` about `center` through `grid`'s links. `false` (and an empty window) when `center` is off the grid.
    pub fn build(&mut self, grid: &Grid, center: CellId, r: u32) -> bool {
        self.cells.clear();
        self.queue.clear();
        self.taken.clear();
        if grid.dims().coords(center).is_none() {
            self.r = 0;
            self.side = 0;
            return false;
        }
        self.r = i64::from(r);
        self.side = 2 * self.r + 1;
        self.cells.resize((self.side * self.side) as usize, UNRESOLVED);
        let origin = self.local(0, 0).expect("the centre is in its window");
        self.cells[origin] = center;
        self.taken.insert(center);
        self.queue.push(origin);
        let mut head = 0;
        while head < self.queue.len() {
            let at = self.queue[head];
            head += 1;
            let here = self.cells[at];
            let (lx, ly) = ((at as i64) % self.side - self.r, (at as i64) / self.side - self.r);
            for (face, dx, dy) in PLANAR {
                let Some(next_local) = self.local(lx + dx, ly + dy) else {
                    continue;
                };
                if self.cells[next_local] != UNRESOLVED {
                    continue;
                }
                let Some((next, back)) = grid.link(here, face) else {
                    continue;
                };
                if back != face.opposite() || !self.taken.insert(next) {
                    continue;
                }
                self.cells[next_local] = next;
                self.queue.push(next_local);
            }
        }
        true
    }

    fn local(&self, dx: i64, dy: i64) -> Option<usize> {
        let (x, y) = (dx + self.r, dy + self.r);
        ((x as u64) < self.side as u64 && (y as u64) < self.side as u64).then(|| (y * self.side + x) as usize)
    }

    /// The window's radius.
    #[must_use]
    pub const fn radius(&self) -> i64 {
        self.r
    }

    /// The real cell offset (dx, dy) stands for, or `None` when it is unresolved or outside the window.
    #[must_use]
    pub fn at(&self, dx: i64, dy: i64) -> Option<u32> {
        let c = *self.cells.get(self.local(dx, dy)?)?;
        (c != UNRESOLVED).then_some(c)
    }

    /// Every resolved real cell and its offset.
    #[must_use]
    pub fn offsets(&self) -> HashMap<u32, (i64, i64)> {
        let mut out = HashMap::with_capacity(self.taken.len());
        for (i, &c) in self.cells.iter().enumerate() {
            if c != UNRESOLVED {
                out.insert(c, ((i as i64) % self.side - self.r, (i as i64) / self.side - self.r));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::{Endpoint, FaceLink, GridDims};

    /// Two 8x8 levels: level 0's west column (x 0) joined to level 1's east column (x 7), each row to the same row: level 1 lies west of
    /// level 0 as one plane.
    fn seam_grid() -> (Grid, GridDims) {
        let dims = GridDims::new(8, 8, 2).unwrap();
        let mut g = Grid::new(dims);
        let links: Vec<FaceLink> = (0..8)
            .map(|y| FaceLink {
                near: Endpoint { cell: dims.index(0, y, 0).unwrap(), face: Face::West, generation: 0 },
                far: Some(Endpoint { cell: dims.index(7, y, 1).unwrap(), face: Face::East, generation: 0 }),
            })
            .collect();
        g.set_connection(9, &links, false).unwrap();
        (g, dims)
    }

    #[test]
    fn a_plain_window_is_the_coordinates_and_the_map_edge_is_unresolved() {
        let dims = GridDims::new(8, 8, 1).unwrap();
        let g = Grid::new(dims);
        let mut w = SeamWindow::new();
        assert!(w.build(&g, dims.index(1, 1, 0).unwrap(), 2));
        assert_eq!(w.at(1, 2), dims.index(2, 3, 0));
        assert_eq!(w.at(-2, 0), None, "off the map");
        assert_eq!(w.at(3, 0), None, "outside the window");
        assert!(!w.build(&g, 999, 2));
    }

    #[test]
    fn offsets_past_a_seam_resolve_on_the_linked_level() {
        let (g, dims) = seam_grid();
        let mut w = SeamWindow::new();
        let centre = dims.index(1, 4, 0).unwrap();
        assert!(g.has_ports_near(centre, 3));
        assert!(!g.has_ports_near(dims.index(6, 4, 0).unwrap(), 3));
        w.build(&g, centre, 3);
        assert_eq!(w.at(-1, 0), dims.index(0, 4, 0));
        assert_eq!(w.at(-2, 0), dims.index(7, 4, 1), "past the seam: the linked level");
        assert_eq!(w.at(-3, 2), dims.index(6, 6, 1));
        assert_eq!(w.at(2, -3), dims.index(3, 1, 0));
        let offsets = w.offsets();
        assert_eq!(offsets[&dims.index(6, 6, 1).unwrap()], (-3, 2));
        // The displaced backing neighbour (level 1's x 0 next to... nothing here) and level 0's own west edge are not reached twice.
        assert_eq!(offsets.len(), 49);
    }

    #[test]
    fn a_rotated_link_is_not_followed() {
        let dims = GridDims::new(8, 8, 2).unwrap();
        let mut g = Grid::new(dims);
        let link = FaceLink {
            near: Endpoint { cell: dims.index(0, 4, 0).unwrap(), face: Face::West, generation: 0 },
            far: Some(Endpoint { cell: dims.index(3, 7, 1).unwrap(), face: Face::North, generation: 0 }),
        };
        g.set_connection(3, &[link], false).unwrap();
        let mut w = SeamWindow::new();
        w.build(&g, dims.index(1, 4, 0).unwrap(), 2);
        assert_eq!(w.at(-2, 0), None);
    }
}
