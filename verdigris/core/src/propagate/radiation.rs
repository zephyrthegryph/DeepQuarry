//! Radiation shielding (`simulation.md` §8): a per-cell transmission layer
//! and pulses that attenuate a ray from the source to each target.
//!
//! DM owns what shields: it sends a cell's combined transmission (the turf's
//! `rad_insulation` times every movable's on it) whenever that changes, so
//! a pulse reads the layer and never walks turf contents.

use std::collections::HashMap;

use super::Ray;
use super::window::SeamWindow;
use crate::grid::{ChunkedLayer, GridDims};

/// Per-cell radiation transmission, 1.0 (transparent) by default.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RadiationField {
    /// `1 - transmission`, so an untouched chunk (all zero) is transparent.
    absorbed: ChunkedLayer<f32>,
}

/// A pulse target's result when it is out of range, on another z-level or
/// outside the grid.
pub const OUT_OF_RANGE: f32 = -1.0;

/// Minimum number of independent rays given to one worker.
pub const RAYS_PER_CHUNK: usize = 256;

impl RadiationField {
    #[must_use]
    pub fn new(dims: GridDims) -> Self {
        Self {
            absorbed: ChunkedLayer::new(dims),
        }
    }

    #[must_use]
    pub const fn dims(&self) -> GridDims {
        self.absorbed.dims()
    }

    /// Sets a cell's transmission (clamped to 0..=1). `false` outside the grid.
    pub fn set_transmission(&mut self, cell: u32, transmission: f32) -> bool {
        let t = if transmission.is_finite() {
            transmission.clamp(0.0, 1.0)
        } else {
            1.0
        };
        self.absorbed.set(cell, 1.0 - t)
    }

    /// A cell's transmission; 1.0 outside the grid.
    #[must_use]
    pub fn transmission(&self, cell: u32) -> f32 {
        1.0 - self.absorbed.get(cell).unwrap_or(0.0)
    }

    /// Fraction of a pulse from `from` that reaches `to`: the product of the
    /// transmission of every cell after the source, the target's own cell
    /// included (a mob inside a locker is shielded by the locker). Stops
    /// once the product is below `cutoff`. 1.0 when `from == to`.
    #[must_use]
    pub fn path_transmission(&self, from: u32, to: u32, cutoff: f32) -> f32 {
        if from == to {
            return 1.0;
        }
        let Some(ray) = Ray::new(self.dims(), from, to) else {
            return 0.0;
        };
        let hit = ray.attenuate(1.0, cutoff, |cell| self.transmission(cell));
        if hit.stopped_at.is_some() {
            return hit.remaining;
        }
        hit.remaining * self.transmission(to)
    }

    /// One pulse: the path transmission from the zero-based `source` to each
    /// zero-based target, or [`OUT_OF_RANGE`] for targets on another z-level,
    /// farther than `range` (Chebyshev, like DM's `get_dist`) or off the grid.
    #[must_use]
    pub fn pulse(
        &self,
        source: (u32, u32, u32),
        range: u32,
        cutoff: f32,
        targets: &[(u32, u32, u32)],
    ) -> Vec<f32> {
        let dims = self.dims();
        let Some(from) = dims.index(source.0, source.1, source.2) else {
            return vec![OUT_OF_RANGE; targets.len()];
        };
        targets
            .iter()
            .map(|&(x, y, z)| {
                if z != source.2 || x.abs_diff(source.0).max(y.abs_diff(source.1)) > range {
                    return OUT_OF_RANGE;
                }
                dims.index(x, y, z)
                    .map_or(OUT_OF_RANGE, |to| self.path_transmission(from, to, cutoff))
            })
            .collect()
    }

    /// Trace into an ordered output slice directly from packed, one-based
    /// target triples. The source is zero-based, as in [Self::pulse]. The
    /// caller can split the output at any index and pass the corresponding
    /// triples. Each ray's attenuation product remains sequential.
    ///
    /// # Panics
    /// If there is not one output per complete triple.
    pub fn pulse_packed(
        &self,
        source: (u32, u32, u32),
        range: u32,
        cutoff: f32,
        targets: &[f32],
        output: &mut [f32],
    ) {
        let triples = targets.chunks_exact(3);
        assert_eq!(output.len(), triples.len());
        let dims = self.dims();
        let Some(from) = dims.index(source.0, source.1, source.2) else {
            output.fill(OUT_OF_RANGE);
            return;
        };
        let coord = |n: f32| (n as u32).wrapping_sub(1);
        for (xyz, slot) in triples.zip(output) {
            let (x, y, z) = (coord(xyz[0]), coord(xyz[1]), coord(xyz[2]));
            *slot = if z != source.2 || x.abs_diff(source.0).max(y.abs_diff(source.1)) > range {
                OUT_OF_RANGE
            } else {
                dims.index(x, y, z)
                    .map_or(OUT_OF_RANGE, |to| self.path_transmission(from, to, cutoff))
            };
        }
    }
}

impl RadiationField {
    /// [`RadiationField::pulse_packed`] across a seam: `window` is the source's [`SeamWindow`] (radius at least `range`) and `offsets` its
    /// [`SeamWindow::offsets`]. A target is placed by its cell's offset in the window (a target the window does not reach is
    /// [`OUT_OF_RANGE`]), the range is the Chebyshev length of that offset, and the ray is the same symmetric line drawn over the window's
    /// offsets, each cell's transmission read from the real cell the offset stands for (an unresolved offset stops the pulse: transmission 0).
    /// Within one level this is exactly [`RadiationField::pulse_packed`] (the same cells in the same order: the window keeps the row-major
    /// order the plain ray's canonical start depends on).
    ///
    /// # Panics
    /// If there is not one output per complete triple.
    pub fn pulse_window(
        &self,
        window: &SeamWindow,
        offsets: &HashMap<u32, (i64, i64)>,
        range: u32,
        cutoff: f32,
        targets: &[f32],
        output: &mut [f32],
    ) {
        let triples = targets.chunks_exact(3);
        assert_eq!(output.len(), triples.len());
        let dims = self.dims();
        let r = window.radius();
        let side = (2 * r + 1) as u32;
        let local_dims = GridDims::new(side, side, 1).expect("a window is a small square");
        let local = |dx: i64, dy: i64| ((dx + r) + (dy + r) * i64::from(side)) as u32;
        let coord = |n: f32| (n as u32).wrapping_sub(1);
        for (xyz, slot) in triples.zip(output) {
            let target = dims.index(coord(xyz[0]), coord(xyz[1]), coord(xyz[2]));
            let Some(&(dx, dy)) = target.and_then(|t| offsets.get(&t)) else {
                *slot = OUT_OF_RANGE;
                continue;
            };
            if dx.unsigned_abs().max(dy.unsigned_abs()) > u64::from(range) {
                *slot = OUT_OF_RANGE;
                continue;
            }
            if (dx, dy) == (0, 0) {
                *slot = 1.0;
                continue;
            }
            let Some(ray) = Ray::new(local_dims, local(0, 0), local(dx, dy)) else {
                *slot = OUT_OF_RANGE;
                continue;
            };
            let transmission = |lc: u32| {
                let (lx, ly) = (i64::from(lc % side) - r, i64::from(lc / side) - r);
                window.at(lx, ly).map_or(0.0, |c| self.transmission(c))
            };
            let hit = ray.attenuate(1.0, cutoff, transmission);
            *slot = if hit.stopped_at.is_some() {
                hit.remaining
            } else {
                hit.remaining * self.transmission(target.expect("placed targets are cells"))
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pool::Pool;

    /// The same shielded scene on one level and split across a seam onto another level: every target gets the same transmission, bit for
    /// bit; with no seam the window pulse is the plain pulse.
    #[test]
    fn a_pulse_across_a_seam_is_the_pulse_on_one_level_translated() {
        use crate::grid::{Endpoint, Face, FaceLink, Grid};
        let dims = GridDims::new(32, 32, 2).unwrap();
        let mut plain = RadiationField::new(dims);
        let mut split = RadiationField::new(dims);
        // Scene: x 0..12, y 0..12. On one level at (x + 10, y + 10, 0); split: x >= 6 there, x < 6 at (x + 20, y + 3, 1).
        let one = |x: u32, y: u32| dims.index(x + 10, y + 10, 0).unwrap();
        let two = |x: u32, y: u32| if x >= 6 { one(x, y) } else { dims.index(x + 20, y + 3, 1).unwrap() };
        for (x, y, t) in [(7, 5, 0.5), (4, 6, 0.3), (3, 3, 0.8), (8, 8, 0.0), (5, 9, 0.6)] {
            plain.set_transmission(one(x, y), t);
            split.set_transmission(two(x, y), t);
        }
        let mut grid = Grid::new(dims);
        let links: Vec<FaceLink> = (0..12)
            .map(|y| FaceLink {
                near: Endpoint { cell: two(6, y), face: Face::West, generation: 0 },
                far: Some(Endpoint { cell: two(5, y), face: Face::East, generation: 0 }),
            })
            .collect();
        grid.set_connection(1, &links, false).unwrap();
        let triple = |c: u32| {
            let (x, y, z) = dims.coords(c).unwrap();
            [(x + 1) as f32, (y + 1) as f32, (z + 1) as f32]
        };
        let mut window = SeamWindow::new();
        for (sx, sy) in [(9u32, 6u32), (6, 2), (11, 11)] {
            let targets: Vec<(u32, u32)> = (0..12).flat_map(|y| (0..12).map(move |x| (x, y))).collect();
            let plain_flat: Vec<f32> = targets.iter().flat_map(|&(x, y)| triple(one(x, y))).collect();
            let split_flat: Vec<f32> = targets.iter().flat_map(|&(x, y)| triple(two(x, y))).collect();
            let (px, py, pz) = dims.coords(one(sx, sy)).unwrap();
            let mut expected = vec![0.0; targets.len()];
            plain.pulse_packed((px, py, pz), 8, 0.05, &plain_flat, &mut expected);
            let mut got = vec![0.0; targets.len()];
            assert!(grid.has_ports_near(two(sx, sy), 8));
            window.build(&grid, two(sx, sy), 8);
            split.pulse_window(&window, &window.offsets(), 8, 0.05, &split_flat, &mut got);
            assert!(expected.iter().zip(&got).all(|(a, b)| a.to_bits() == b.to_bits()), "source ({sx},{sy}): {expected:?} against {got:?}");
            // No seam near: the window pulse is the plain one.
            let lone = Grid::new(dims);
            window.build(&lone, one(sx, sy), 8);
            let mut same = vec![0.0; targets.len()];
            plain.pulse_window(&window, &window.offsets(), 8, 0.05, &plain_flat, &mut same);
            assert!(expected.iter().zip(&same).all(|(a, b)| a.to_bits() == b.to_bits()));
        }
    }

    #[test]
    fn radiation_batch_matches_scalar_bits_and_order() {
        let mut f = field();
        f.set_transmission(at(&f, 6, 2), 0.3);
        f.set_transmission(at(&f, 7, 2), 0.7);
        let mut pool = Pool::new(3, "radiation-test").unwrap();
        // Includes the source, a duplicate, another level, zero and
        // fractional coordinates, off-grid and early cutoff rays.
        let packed: Vec<_> = [
            3.0, 3.0, 1.0, 9.0, 3.0, 1.0, 7.0, 3.0, 1.0, 3.0, 3.0, 2.0, 0.0, 1.0, 1.0, 17.0, 2.0,
            1.0, 9.5, 3.0, 1.0, 9.0, 3.0, 1.0,
        ]
        .into_iter()
        .cycle()
        .take(4099 * 3)
        .collect();
        let targets: Vec<_> = packed
            .chunks_exact(3)
            .map(|t| {
                let c = |v: f32| (v as u32).wrapping_sub(1);
                (c(t[0]), c(t[1]), c(t[2]))
            })
            .collect();
        for (source, range, cutoff) in [
            ((2, 2, 0), 12, 0.0),
            ((2, 2, 0), 6, 0.4),
            ((16, 0, 0), 30, 0.1),
        ] {
            for len in [0, 1, 255, 256, 1024, targets.len()] {
                let expected = f.pulse(source, range, cutoff, &targets[..len]);
                let mut actual = vec![f32::NAN; len];
                pool.batch_mut(&mut actual, RAYS_PER_CHUNK, |start, out| {
                    let triples = &packed[start * 3..(start + out.len()) * 3];
                    f.pulse_packed(source, range, cutoff, triples, out);
                });
                assert!(
                    actual
                        .iter()
                        .zip(&expected)
                        .all(|(a, b)| a.to_bits() == b.to_bits())
                );
            }
        }
        pool.shutdown();
    }

    #[test]
    #[ignore = "release microbenchmark: ordered radiation rays, excludes host transfers"]
    fn radiation_batch_benchmark() {
        use std::hint::black_box;
        use std::time::Instant;

        let mut pool = Pool::new(4, "radiation-bench").unwrap();
        let mut f = RadiationField::new(GridDims::new(96, 96, 1).unwrap());
        for y in 0..96 {
            f.set_transmission(at(&f, 50, y), 0.6);
        }
        for n in [120, 1024, 8192] {
            let packed: Vec<_> = (0..n)
                .flat_map(|i| [(i * 17 % 96 + 1) as f32, (i * 37 % 95 + 1) as f32, 1.0])
                .collect();
            let mut out = vec![0.0; n];
            for range in [14, 48] {
                let run = |start: usize, chunk: &mut [f32]| {
                    let triples = &packed[start * 3..(start + chunk.len()) * 3];
                    f.pulse_packed((48, 48, 0), range, 0.05, triples, chunk);
                };
                for parallel in [false, true] {
                    let start = Instant::now();
                    for _ in 0..100 {
                        if parallel {
                            pool.batch_mut(&mut out, RAYS_PER_CHUNK, run);
                        } else {
                            run(0, &mut out);
                        }
                        black_box(&out);
                    }
                    eprintln!(
                        "radiation n={n} range={range} parallel={parallel} per pulse {:?}",
                        start.elapsed() / 100
                    );
                }
            }
        }
        pool.shutdown();
    }

    fn field() -> RadiationField {
        RadiationField::new(GridDims::new(16, 16, 2).unwrap())
    }

    fn at(f: &RadiationField, x: u32, y: u32) -> u32 {
        f.dims().index(x, y, 0).unwrap()
    }

    #[test]
    fn open_space_is_transparent() {
        let f = field();
        assert_eq!(
            f.pulse((2, 2, 0), 10, 0.1, &[(8, 2, 0), (2, 2, 0)]),
            vec![1.0, 1.0]
        );
    }

    #[test]
    fn a_wall_shields() {
        let mut f = field();
        f.set_transmission(at(&f, 5, 2), 0.6);
        let r = f.pulse((2, 2, 0), 10, 0.0, &[(8, 2, 0), (8, 8, 0)]);
        assert!((r[0] - 0.6).abs() < 1e-6);
        assert_eq!(r[1], 1.0, "a target off the wall's line is unshielded");
    }

    #[test]
    fn the_source_cell_does_not_shield_but_the_target_cell_does() {
        let mut f = field();
        f.set_transmission(at(&f, 2, 2), 0.5);
        f.set_transmission(at(&f, 6, 2), 0.5);
        let r = f.pulse((2, 2, 0), 10, 0.0, &[(6, 2, 0)]);
        assert!((r[0] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn full_insulation_blocks_and_cuts_off() {
        let mut f = field();
        f.set_transmission(at(&f, 4, 4), 0.0);
        assert_eq!(f.pulse((1, 1, 0), 10, 0.05, &[(7, 7, 0)]), vec![0.0]);
    }

    #[test]
    fn range_z_and_edges() {
        let f = field();
        let r = f.pulse(
            (0, 0, 0),
            3,
            0.0,
            &[(4, 0, 0), (3, 3, 0), (0, 0, 1), (16, 0, 0)],
        );
        assert_eq!(r, vec![OUT_OF_RANGE, 1.0, OUT_OF_RANGE, OUT_OF_RANGE]);
    }

    #[test]
    fn clearing_a_cell_restores_transmission() {
        let mut f = field();
        let c = at(&f, 3, 3);
        f.set_transmission(c, 0.2);
        f.set_transmission(c, 1.0);
        assert_eq!(f.transmission(c), 1.0);
    }
}
