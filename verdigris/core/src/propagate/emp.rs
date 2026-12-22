//! EMP falloff (`simulation.md` §8): severity bands by distance from the
//! epicentre, measured along rays from the centre (Chebyshev steps, the same
//! as DM's `get_dist`). DM's `emp_act` ladder decides what each band does.

use super::Ray;
use super::window::SeamWindow;
use crate::grid::{Grid, GridDims};

/// The clipped square an EMP covers and a severity per cell in it, row by
/// row (x fastest), which is the order of DM's `block()`.
///
/// A severity is `EMP_HEAVY` (1) .. `EMP_HARMLESS` (4). A value ending in
/// `.5` is a coin flip between the two neighbouring severities (the ring
/// exactly at a band's radius).
#[derive(Clone, Debug, PartialEq)]
pub struct EmpFalloff {
    /// Zero-based inclusive bounds on the epicentre's z-level.
    pub min: (u32, u32),
    pub max: (u32, u32),
    pub severity: Vec<f32>,
}

/// Severity at `distance` for band radii `ranges` (each at least the one
/// before; DM normalises them). Mirrors the ladder `empulse()` used.
#[must_use]
pub fn severity_at(distance: u32, ranges: [u32; 4]) -> Option<f32> {
    let [first, second, third, fourth] = ranges;
    Some(if distance < first {
        1.0
    } else if distance == first {
        1.5
    } else if distance < second {
        2.0
    } else if distance == second {
        2.5
    } else if distance < third {
        3.0
    } else if distance == third {
        2.5
    } else if distance <= fourth {
        4.0
    } else {
        return None;
    })
}

/// Falloff around the zero-based `centre`; `None` if it is off the grid.
#[must_use]
pub fn falloff(dims: GridDims, centre: (u32, u32, u32), ranges: [u32; 4]) -> Option<EmpFalloff> {
    let from = dims.index(centre.0, centre.1, centre.2)?;
    let reach = ranges[3];
    let min = (
        centre.0.saturating_sub(reach),
        centre.1.saturating_sub(reach),
    );
    let max = (
        centre.0.saturating_add(reach).min(dims.max_x() - 1),
        centre.1.saturating_add(reach).min(dims.max_y() - 1),
    );
    let mut severity = Vec::with_capacity(((max.0 - min.0 + 1) * (max.1 - min.1 + 1)) as usize);
    for y in min.1..=max.1 {
        for x in min.0..=max.0 {
            let to = dims.index(x, y, centre.2)?;
            let steps = Ray::new(dims, from, to).map_or(u32::MAX, |r| r.steps());
            severity.push(severity_at(steps, ranges).unwrap_or(0.0));
        }
    }
    Some(EmpFalloff { min, max, severity })
}

/// Every cell an EMP about `centre` reaches and its severity (as [`falloff`] gives it), in the order of DM's `block()` over the square: row by
/// row, x fastest. With no connection near ([`Grid::has_ports_near`]) the square is the epicentre's level clipped at the map edge, exactly
/// [`falloff`]'s; beside a seam it is a [`SeamWindow`] of radius `ranges[3]`, each offset its real cell (on whatever level the seam leads to)
/// at the severity of its Chebyshev offset, an unresolved offset left out. Empty when `centre` is off the grid.
#[must_use]
pub fn falloff_cells(grid: &Grid, centre: u32, ranges: [u32; 4], window: &mut SeamWindow) -> Vec<(u32, f32)> {
    let dims = grid.dims();
    let Some((x, y, z)) = dims.coords(centre) else {
        return Vec::new();
    };
    let reach = ranges[3];
    let seam_reach = reach.min(dims.max_x().max(dims.max_y()));
    if !grid.has_ports_near(centre, seam_reach) {
        let Some(f) = falloff(dims, (x, y, z), ranges) else {
            return Vec::new();
        };
        let width = f.max.0 - f.min.0 + 1;
        return f
            .severity
            .iter()
            .enumerate()
            .filter_map(|(i, &s)| {
                let (cx, cy) = (f.min.0 + i as u32 % width, f.min.1 + i as u32 / width);
                Some((dims.index(cx, cy, z)?, s))
            })
            .collect();
    }
    window.build(grid, centre, seam_reach);
    let r = i64::from(seam_reach);
    let mut out = Vec::with_capacity(((2 * r + 1) * (2 * r + 1)) as usize);
    for dy in -r..=r {
        for dx in -r..=r {
            let Some(cell) = window.at(dx, dy) else {
                continue;
            };
            let steps = dx.unsigned_abs().max(dy.unsigned_abs()) as u32;
            out.push((cell, severity_at(steps, ranges).unwrap_or(0.0)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With no seam the cell list is the falloff square; across a seam the same offsets land on the linked level at the same severities.
    #[test]
    fn falloff_cells_follow_a_seam() {
        use crate::grid::{Endpoint, Face, FaceLink};
        let dims = GridDims::new(20, 20, 2).unwrap();
        let mut g = Grid::new(dims);
        let mut w = SeamWindow::new();
        let centre = dims.index(2, 10, 0).unwrap();
        let ranges = [1, 2, 3, 4];
        let plain = falloff_cells(&g, centre, ranges, &mut w);
        let f = falloff(dims, (2, 10, 0), ranges).unwrap();
        assert_eq!(plain.iter().map(|p| p.1).collect::<Vec<_>>(), f.severity);
        assert_eq!(plain.len(), 7 * 9, "clipped at the west edge");
        let links: Vec<FaceLink> = (0..20)
            .map(|y| FaceLink {
                near: Endpoint { cell: dims.index(0, y, 0).unwrap(), face: Face::West, generation: 0 },
                far: Some(Endpoint { cell: dims.index(19, y, 1).unwrap(), face: Face::East, generation: 0 }),
            })
            .collect();
        g.set_connection(1, &links, false).unwrap();
        let seam = falloff_cells(&g, centre, ranges, &mut w);
        assert_eq!(seam.len(), 9 * 9, "the square continues past the seam");
        let at = |c: u32| seam.iter().find(|p| p.0 == c).map(|p| p.1);
        // Level 0's x 0 is offset -2; past the seam level 1's x 19 is -3 and x 18 is -4.
        assert_eq!(at(dims.index(19, 10, 1).unwrap()), Some(2.5), "three away: the third band's edge");
        assert_eq!(at(dims.index(18, 10, 1).unwrap()), Some(4.0), "four away: harmless");
        assert_eq!(at(dims.index(19, 12, 1).unwrap()), Some(2.5));
        assert_eq!(at(dims.index(4, 10, 0).unwrap()), Some(2.5), "two east on the epicentre's own level, as before");
    }

    #[test]
    fn rings_by_distance() {
        let dims = GridDims::new(32, 32, 1).unwrap();
        let f = falloff(dims, (10, 10, 0), [1, 2, 3, 4]).unwrap();
        assert_eq!((f.min, f.max), ((6, 6), (14, 14)));
        let sev = |x: u32, y: u32| f.severity[((y - 6) * 9 + (x - 6)) as usize];
        assert_eq!(sev(10, 10), 1.0);
        assert_eq!(sev(11, 11), 1.5);
        assert_eq!(sev(12, 10), 2.5);
        assert_eq!(sev(13, 7), 2.5);
        assert_eq!(sev(14, 14), 4.0);
    }

    #[test]
    fn clipped_at_map_edges() {
        let dims = GridDims::new(8, 8, 1).unwrap();
        let f = falloff(dims, (0, 7, 0), [1, 2, 3, 4]).unwrap();
        assert_eq!((f.min, f.max), ((0, 3), (4, 7)));
        assert_eq!(f.severity.len(), 25);
        assert!(f.severity.iter().all(|&s| s >= 1.0));
    }
}
