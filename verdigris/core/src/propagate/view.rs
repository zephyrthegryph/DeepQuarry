//! Sight over a blocking layer of the [`Grid`](crate::grid::Grid): which cells
//! of one z-level a viewer at `center` sees within a square `range`, through
//! cells that block [`BlockKind::Opacity`] (or any kind).
//!
//! A cell blocks sight when any of its faces is blocked: an opaque atom makes
//! its whole turf opaque, border ones included. Light, line of sight for AI and
//! the like read this one layer; DM feeds it from turf `directional_opacity`
//! (`code/domains/verdigris/sight/`).
//!
//! The walk is symmetric shadowcasting, chosen for how it looks rather than to
//! copy BYOND's `view()`:
//! - The square around the viewer is cast as four quadrants (north, east,
//!   south, west), row by row outwards. Each row keeps the open interval of
//!   slopes still lit; a blocking cell narrows it for the rows behind.
//! - A clear cell is seen only when its centre lies inside the lit interval,
//!   so sight is symmetric: if a floor sees another floor, that floor sees it
//!   back. Nothing pops in or out at the edge of a shadow as the viewer moves.
//! - A blocking cell is seen when any part of it is lit, so a wall shows its
//!   whole face; then every blocking cell next to (by side) a seen clear cell
//!   is seen too, so a lit room never has a dark notch in its wall.
//! - Two blocking cells that touch only at a corner close the gap between
//!   them: a clear cell whose two neighbours toward the viewer both block is
//!   dark and passes nothing on, so no light squeezes through a wall seam.
//! - The viewer's own cell is clear for the walk (a viewer inside a wall still
//!   looks out) and is always seen.
//!
//! Slopes are exact rationals, so the result depends only on the layer and
//! the inputs.
//!
//! Across a seam (a published connection near the viewer, [`Grid::has_ports_near`]) the square is a
//! [`SeamWindow`]: each offset is the real cell it stands for through the grid's links, possibly on another
//! level, its opacity read from that cell, and the cells seen are reported as those real cells (each once).
//! An offset the window cannot resolve blocks and is never reported. With no connection near, the walk reads
//! plain coordinates exactly as before.
#[cfg(test)]
use crate::grid::Dir;
use crate::grid::{BlockKind, Grid};
use super::window::SeamWindow;

/// A slope `num / den` (`den > 0`), compared exactly.
#[derive(Clone, Copy)]
struct Slope {
    num: i64,
    den: i64,
}

impl Slope {
    fn le(self, other: Slope) -> bool {
        self.num * other.den <= other.num * self.den
    }
}

// The six face bits leave space for visibility in the same byte.
const SEEN: u8 = 0x80;
const FULL: u8 = 0b1111;
/// An offset a seam window could not resolve: it blocks and is never reported.
const UNKNOWN: u8 = 0x40;

#[derive(Default)]
struct Window {
    r: i64,
    left: i64,
    bottom: i64,
    width: i64,
    height: i64,
    cells: Vec<u8>,
    /// Set while a walk reads its square through the grid's links.
    seam: Option<SeamWindow>,
    seam_on: bool,
}

impl Window {
    fn idx(&self, dx: i64, dy: i64) -> Option<usize> {
        let (x, y) = (dx - self.left, dy - self.bottom);
        ((x as u64) < self.width as u64 && (y as u64) < self.height as u64)
            .then(|| (y * self.width + x) as usize)
    }

    /// Off the map counts as blocking. The viewer's own turf is clear for the cast,
    /// but keeps its actual faces for the shape key.
    fn blocks(&self, dx: i64, dy: i64) -> bool {
        (dx, dy) != (0, 0) && self.idx(dx, dy).is_none_or(|i| self.cells[i] & !SEEN != 0)
    }

    fn reveal(&mut self, dx: i64, dy: i64) {
        if let Some(i) = self.idx(dx, dy) {
            self.cells[i] |= SEEN;
        }
    }

    fn seen_floor(&self, dx: i64, dy: i64) -> bool {
        (dx, dy) == (0, 0) || self.idx(dx, dy).is_some_and(|i| self.cells[i] == SEEN)
    }
}

/// Quadrant `q` maps (depth, column) to an offset from the viewer.
fn offset(q: u8, depth: i64, col: i64) -> (i64, i64) {
    match q {
        0 => (col, depth),   // north
        1 => (depth, -col),  // east
        2 => (-col, -depth), // south
        _ => (-depth, col),  // west
    }
}

/// floor(n + 1/2) and ceil(n - 1/2) of `depth * slope`.
fn round_ties_up(depth: i64, s: Slope) -> i64 {
    (2 * depth * s.num + s.den).div_euclid(2 * s.den)
}

fn round_ties_down(depth: i64, s: Slope) -> i64 {
    -((-2 * depth * s.num + s.den).div_euclid(2 * s.den))
}

fn cast(win: &mut Window, q: u8, depth: i64, mut start: Slope, end: Slope) {
    if depth > win.r || !start.le(end) {
        return;
    }
    let lo = round_ties_up(depth, start);
    let hi = round_ties_down(depth, end);
    let mut prev_blocks: Option<bool> = None;
    for col in lo..=hi {
        let (dx, dy) = offset(q, depth, col);
        let wall = win.blocks(dx, dy);
        // A clear cell behind a diagonal seam (both its neighbours toward the
        // viewer block) is shut off: it stays dark and passes no light on.
        let seam = !wall && col != 0 && {
            let (vx, vy) = offset(q, depth - 1, col);
            let (hx, hy) = offset(q, depth, col - col.signum());
            win.blocks(vx, vy) && win.blocks(hx, hy)
        };
        let blocks = wall || seam;
        // A clear cell counts only when its centre is inside the lit interval.
        let centre = Slope {
            num: col,
            den: depth,
        };
        if wall || (!seam && start.le(centre) && centre.le(end)) {
            win.reveal(dx, dy);
        }
        match prev_blocks {
            Some(true) if !blocks => {
                start = Slope {
                    num: 2 * col - 1,
                    den: 2 * depth,
                }
            }
            Some(false) if blocks => {
                cast(
                    win,
                    q,
                    depth + 1,
                    start,
                    Slope {
                        num: 2 * col - 1,
                        den: 2 * depth,
                    },
                );
            }
            _ => {}
        }
        prev_blocks = Some(blocks);
    }
    if prev_blocks == Some(false) {
        cast(win, q, depth + 1, start, end);
    }
}

/// The cells `center` sees within `range` ([`view`]) and their shape key from the one walk: `"{margin}|{offsets}|{blocked}"`, the cells seen in
/// [`view`] order as `dx,dy` pairs joined by commas, a cell whose faces are all blocked (`0b1111`) listed under `blocked` and the rest under `offsets`.
/// `margin` is the text DM prints for it. The key names a light's reach (client lighting, `code/content/lighting/client_shadow.dm`): an opacity change
/// that leaves it as it was changes nothing. `None` when `center` is off the grid.
#[must_use]
pub fn keyed_view(
    grid: &Grid,
    kind: BlockKind,
    center: u32,
    range: u32,
    margin: &str,
) -> Option<(String, Vec<u32>)> {
    ViewScratch::default().keyed_view(grid, kind, center, range, margin, |_, _, _| {})
}

/// The cells `center` sees within `range` on its own z-level, the centre
/// first, then in window order. Empty if `center` is outside the grid.
#[must_use]
pub fn view(grid: &Grid, kind: BlockKind, center: u32, range: u32) -> Vec<u32> {
    ViewScratch::default().view(grid, kind, center, range)
}

/// Reusable workspace for successive sight and light queries. Only capacity is
/// reused: the clipped window is filled from the current grid for every walk.
#[derive(Default)]
pub struct ViewScratch {
    window: Window,
    blocked: String,
    seam_offsets: String,
}

impl ViewScratch {
    /// [`view`] with reusable storage.
    #[must_use]
    pub fn view(&mut self, grid: &Grid, kind: BlockKind, center: u32, range: u32) -> Vec<u32> {
        self.window.walk(grid, kind, center, range, |_, _, _, _| {})
    }

    /// [`keyed_view`] with each visible offset and its real cell also passed to `visit` in output order.
    /// The corner layer uses those same offsets to index the light's reach. Across a seam the key has a fourth
    /// section, the offset of every cell reported in output order (`"margin|offsets|blocked|dx,dy,..."`), so DM
    /// can place each real cell in the light's window; a key with no seam near is exactly as before.
    pub fn keyed_view(
        &mut self,
        grid: &Grid,
        kind: BlockKind,
        center: u32,
        range: u32,
        margin: &str,
        mut visit: impl FnMut(i32, i32, u32),
    ) -> Option<(String, Vec<u32>)> {
        self.blocked.clear();
        self.seam_offsets.clear();
        // Most light footprints fit single-digit coordinates (four bytes per pair
        // before signs). Limit the reservation for large or heavily occluded views.
        let side = range.min(8) as usize * 2 + 1;
        let mut key = String::with_capacity(margin.len() + 2 + side * side * 4);
        key.push_str(margin);
        key.push('|');
        let prefix = key.len();
        let seam_offsets = &mut self.seam_offsets;
        let cells = self.window.walk(grid, kind, center, range, |dx, dy, wall, cell| {
            visit(dx as i32, dy as i32, cell);
            if !seam_offsets.is_empty() {
                seam_offsets.push(',');
            }
            coordinate(seam_offsets, dx);
            seam_offsets.push(',');
            coordinate(seam_offsets, dy);
            let (text, start) = if wall {
                (&mut self.blocked, 0)
            } else {
                (&mut key, prefix)
            };
            if text.len() > start {
                text.push(',');
            }
            coordinate(text, dx);
            text.push(',');
            coordinate(text, dy);
        });
        if cells.is_empty() {
            return None;
        }
        key.push('|');
        key.push_str(&self.blocked);
        if self.window.seam_on {
            key.push('|');
            key.push_str(&self.seam_offsets);
        }
        Some((key, cells))
    }

    /// Whether the last walk read its square through a seam window.
    #[must_use]
    pub const fn crossed_seam(&self) -> bool {
        self.window.seam_on
    }
}

/// Most offsets in the lighting pass need just a sign and one digit.
fn coordinate(text: &mut String, value: i64) {
    use std::fmt::Write;
    if value.unsigned_abs() < 10 {
        if value < 0 {
            text.push('-');
        }
        text.push(char::from(b'0' + value.unsigned_abs() as u8));
    } else {
        write!(text, "{value}").expect("writing to a String");
    }
}

impl Window {
    fn walk(
        &mut self,
        grid: &Grid,
        kind: BlockKind,
        center: u32,
        range: u32,
        visit: impl FnMut(i64, i64, bool, u32),
    ) -> Vec<u32> {
        let dims = grid.dims();
        let Some((cx, cy, _)) = dims.coords(center) else {
            self.seam_on = false;
            return Vec::new();
        };
        // A window wider than the map holds nothing a narrower one would not reach through a seam's plane.
        let seam_range = range.min(dims.max_x().max(dims.max_y()));
        self.seam_on = grid.has_ports_near(center, seam_range);
        if self.seam_on {
            return self.walk_seam(grid, kind, center, seam_range, visit);
        }
        let (cx, cy, r) = (i64::from(cx), i64::from(cy), i64::from(range));
        let stride = i64::from(dims.max_x());
        self.left = (-cx).max(-r);
        self.bottom = (-cy).max(-r);
        let right = (stride - 1 - cx).min(r);
        let top = (i64::from(dims.max_y()) - 1 - cy).min(r);
        self.width = right - self.left + 1;
        self.height = top - self.bottom + 1;
        self.r = right.max(top).max(-self.left).max(-self.bottom);
        self.cells.clear();
        self.cells.reserve((self.width * self.height) as usize);
        for dy in self.bottom..=top {
            let row = i64::from(center) + dy * stride;
            for dx in self.left..=right {
                self.cells.push(grid.blocked(kind, (row + dx) as u32).0);
            }
        }
        self.reveal(0, 0);
        self.collect(center, visit, |dx, dy| (i64::from(center) + dy * stride + dx) as u32)
    }

    /// Casts the filled window and reports what it saw: the centre first, then window order; `cell_at` names
    /// the real cell of an offset.
    fn collect(&mut self, center: u32, mut visit: impl FnMut(i64, i64, bool, u32), cell_at: impl Fn(i64, i64) -> u32) -> Vec<u32> {
        for q in 0..4 {
            cast(
                self,
                q,
                1,
                Slope { num: -1, den: 1 },
                Slope { num: 1, den: 1 },
            );
        }
        let mut out = Vec::with_capacity(self.cells.len().min(1024));
        out.push(center);
        visit(0, 0, self.cells[self.idx(0, 0).unwrap()] & !SEEN == FULL, center);
        for (y, row) in self.cells.chunks_exact(self.width as usize).enumerate() {
            let dy = self.bottom + y as i64;
            for (x, &flags) in row.iter().enumerate() {
                let dx = self.left + x as i64;
                if flags == 0 || flags & UNKNOWN != 0 || (dx, dy) == (0, 0) {
                    continue;
                }
                // A wall beside a seen floor shows its face. Do not propagate this
                // extra visibility to other walls.
                if flags & SEEN == 0
                    && ![(1, 0), (-1, 0), (0, 1), (0, -1)]
                        .into_iter()
                        .any(|(ax, ay)| self.seen_floor(dx + ax, dy + ay))
                {
                    continue;
                }
                let cell = cell_at(dx, dy);
                out.push(cell);
                visit(dx, dy, flags & !SEEN == FULL, cell);
            }
        }
        out
    }

    /// [`Window::walk`] through a seam window: the full square, each offset read from the cell it resolves to,
    /// an unresolved offset blocking.
    fn walk_seam(&mut self, grid: &Grid, kind: BlockKind, center: u32, range: u32, visit: impl FnMut(i64, i64, bool, u32)) -> Vec<u32> {
        let mut seam = self.seam.take().unwrap_or_default();
        seam.build(grid, center, range);
        let r = i64::from(range);
        self.left = -r;
        self.bottom = -r;
        self.width = 2 * r + 1;
        self.height = 2 * r + 1;
        self.r = r;
        self.cells.clear();
        self.cells.reserve((self.width * self.height) as usize);
        for dy in -r..=r {
            for dx in -r..=r {
                self.cells.push(seam.at(dx, dy).map_or(UNKNOWN, |c| grid.blocked(kind, c).0));
            }
        }
        self.reveal(0, 0);
        let out = self.collect(center, visit, |dx, dy| seam.at(dx, dy).expect("a reported offset is resolved"));
        self.seam = Some(seam);
        out
    }
}

#[cfg(test)]
fn key_of(
    grid: &Grid,
    kind: BlockKind,
    center: u32,
    cells: &[u32],
    margin: &str,
) -> Option<String> {
    let dims = grid.dims();
    let (cx, cy, _) = dims.coords(center)?;
    let mut offsets = String::new();
    let mut blocked = String::new();
    for cell in cells {
        let (x, y, _) = dims.coords(*cell)?;
        let (dx, dy) = (i64::from(x) - i64::from(cx), i64::from(y) - i64::from(cy));
        let list = if grid.blocked(kind, *cell) == Dir(0b1111) {
            &mut blocked
        } else {
            &mut offsets
        };
        if !list.is_empty() {
            list.push(',');
        }
        list.push_str(&format!("{dx},{dy}"));
    }
    Some(format!("{margin}|{offsets}|{blocked}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::{Dir, GridDims};
    use std::collections::HashSet;

    fn grid(n: u32) -> Grid {
        Grid::new(GridDims::planar(n, n).expect("dims"))
    }

    fn at(g: &Grid, x: u32, y: u32) -> u32 {
        g.dims().index(x, y, 0).unwrap()
    }

    fn wall(g: &mut Grid, x: u32, y: u32) {
        let c = at(g, x, y);
        g.set_blocked(BlockKind::Opacity, c, Dir::ALL);
    }

    fn seen(g: &Grid, x: u32, y: u32, r: u32) -> HashSet<u32> {
        view(g, BlockKind::Opacity, at(g, x, y), r)
            .into_iter()
            .collect()
    }

    fn blocks(g: &Grid, c: u32) -> bool {
        !g.blocked(BlockKind::Opacity, c).is_empty()
    }

    /// A deterministic scatter of walls (xorshift, no external crates).
    fn scattered(n: u32, seed: u64, per_mille: u64) -> Grid {
        let mut g = grid(n);
        let mut s = seed | 1;
        for y in 0..n {
            for x in 0..n {
                s ^= s << 13;
                s ^= s >> 7;
                s ^= s << 17;
                if s % 1000 < per_mille {
                    wall(&mut g, x, y);
                }
            }
        }
        g
    }

    #[test]
    fn reused_light_queries_follow_edits_resizes_and_level_changes() {
        let mut scratch = ViewScratch::default();
        let kind = BlockKind::Opacity;
        let dims = GridDims::new(9, 5, 2).unwrap();
        let mut g = Grid::new(dims);
        let c = dims.index(1, 2, 0).unwrap();
        let door = dims.index(2, 2, 0).unwrap();
        let behind = dims.index(4, 2, 0).unwrap();
        for mask in [Dir::NONE, Dir(FULL), Dir::EAST, Dir::NONE] {
            g.set_blocked(kind, door, mask);
            let (key, cells) = scratch
                .keyed_view(&g, kind, c, 4, "3.5", |_, _, _| {})
                .unwrap();
            assert_eq!(cells.contains(&behind), mask.is_empty());
            assert_eq!(Some(key), key_of(&g, kind, c, &cells, "3.5"));
            assert_eq!(scratch.view(&g, kind, c, 0), vec![c]);
            assert!(
                scratch
                    .keyed_view(&g, kind, 90, 12, "", |_, _, _| panic!())
                    .is_none()
            );
            let other = c + dims.layer_len();
            let expected: Vec<_> = std::iter::once(other)
                .chain((45..90).filter(|&v| v != other))
                .collect();
            assert_eq!(scratch.view(&g, kind, other, u32::MAX), expected);
        }
        let small = grid(3);
        assert_eq!(
            scratch.view(&small, kind, 0, 12),
            (0..9).collect::<Vec<_>>()
        );
    }

    #[test]
    fn clipped_windows_match_a_full_square_with_opaque_padding() {
        let g = scattered(9, 991, 240);
        let mut padded = grid(23);
        let kind = BlockKind::Opacity;
        let original = |cell| {
            let (x, y, _) = padded.dims().coords(cell)?;
            g.dims().index(x.checked_sub(7)?, y.checked_sub(7)?, 0)
        };
        let mapping: Vec<_> = (0..23 * 23).map(original).collect();
        for (cell, &inside) in mapping.iter().enumerate() {
            let mask = inside.map_or(Dir::ALL, |i| g.blocked(kind, i));
            padded.set_blocked(kind, cell as u32, mask);
        }
        for (cell, &inside) in mapping.iter().enumerate() {
            if let Some(center) = inside {
                let expected: Vec<_> = view(&padded, kind, cell as u32, 7)
                    .into_iter()
                    .filter_map(|i| mapping[i as usize])
                    .collect();
                assert_eq!(view(&g, kind, center, 7), expected);
            }
        }
    }

    #[test]
    fn fused_shape_and_reach_match_coordinate_walk() {
        let mut scratch = ViewScratch::default();
        let kind = BlockKind::Opacity;
        let mut g = scattered(13, 1111, 195);
        for i in (0..169).step_by(7) {
            g.set_blocked(kind, i, Dir(FULL));
        }
        for c in 0..169 {
            let (cx, cy, _) = g.dims().coords(c).unwrap();
            for r in [0, 1, 3, 7, 15] {
                let mut reach = Vec::new();
                let (key, cells) = scratch
                    .keyed_view(&g, kind, c, r, "9", |dx, dy, _| {
                        reach.push((dx, dy));
                    })
                    .unwrap();
                assert_eq!(cells, view(&g, kind, c, r));
                assert_eq!(Some(key), key_of(&g, kind, c, &cells, "9"));
                assert_eq!(cells[0], c);
                assert!(cells[1..].windows(2).all(|pair| pair[0] < pair[1]));
                let expected: Vec<_> = cells
                    .iter()
                    .map(|&cell| {
                        let (x, y, _) = g.dims().coords(cell).unwrap();
                        (x as i32 - cx as i32, y as i32 - cy as i32)
                    })
                    .collect();
                assert_eq!(reach, expected);
            }
        }
    }

    #[test]
    #[ignore = "release benchmark of lighting shape construction"]
    fn bench_light_views() {
        use std::hint::black_box;
        use std::time::Instant;
        let kind = BlockKind::Opacity;
        let mut scratch = ViewScratch::default();
        // A grid with a seam connection on another level (no light's square touches it): the cost of the check alone.
        let mut far = Grid::new(GridDims::new(64, 64, 2).unwrap());
        let base = scattered(64, 23, 130);
        for c in 0..4096 {
            far.set_blocked(kind, c, base.blocked(kind, c));
        }
        let links: Vec<crate::grid::FaceLink> = (0..64)
            .map(|y| crate::grid::FaceLink::aligned(4096 + y * 64 + 10, crate::grid::Face::East, Some(4096 + y * 64 + 40)))
            .collect();
        far.set_connection(1, &links, false).unwrap();
        for (label, g) in [("none", base), ("elsewhere", far)] {
        eprintln!("seams {label}:");
        for r in [3, 7, 12] {
            for fused in [false, true] {
                let start = Instant::now();
                let mut count = 0;
                for i in 0..16384 {
                    let c = i % 4096;
                    let mut reach = Vec::new();
                    let (key, cells) = if fused {
                        scratch
                            .keyed_view(&g, kind, c, r, "4", |x, y, _| reach.push((x, y)))
                            .unwrap()
                    } else {
                        let cells = view(&g, kind, c, r);
                        let key = key_of(&g, kind, c, &cells, "4").unwrap();
                        let (cx, cy, _) = g.dims().coords(c).unwrap();
                        for &cell in &cells {
                            let (x, y, _) = g.dims().coords(cell).unwrap();
                            reach.push((x as i32 - cx as i32, y as i32 - cy as i32));
                        }
                        (key, cells)
                    };
                    count += cells.len();
                    black_box((key, cells, reach));
                }
                eprintln!(
                    "light views range={r} fused={fused} cells={count} elapsed={:?}",
                    start.elapsed()
                );
            }
        }
        }
        // A light beside a seam, every query: the seam window's cost.
        let (g, dims) = {
            let dims = GridDims::new(64, 64, 2).unwrap();
            let mut g = Grid::new(dims);
            let base = scattered(64, 23, 130);
            for c in 0..4096 {
                g.set_blocked(kind, c, base.blocked(kind, c));
                g.set_blocked(kind, c + 4096, base.blocked(kind, c));
            }
            let links: Vec<crate::grid::FaceLink> = (0..64)
                .map(|y| crate::grid::FaceLink {
                    near: crate::grid::Endpoint { cell: y * 64, face: crate::grid::Face::West, generation: 0 },
                    far: Some(crate::grid::Endpoint { cell: 4096 + y * 64 + 63, face: crate::grid::Face::East, generation: 0 }),
                })
                .collect();
            g.set_connection(1, &links, false).unwrap();
            (g, dims)
        };
        for r in [3, 7, 12] {
            let start = Instant::now();
            let mut count = 0;
            for i in 0..16384u32 {
                let c = dims.index(i % 8, (i / 8) % 64, 0).unwrap();
                let mut reach = Vec::new();
                let (key, cells) = scratch.keyed_view(&g, kind, c, r, "4", |x, y, _| reach.push((x, y))).unwrap();
                count += cells.len();
                black_box((key, cells, reach));
            }
            eprintln!("light views beside a seam range={r} cells={count} elapsed={:?}", start.elapsed());
        }
    }

    #[test]
    fn open_room_sees_the_whole_square() {
        let g = grid(11);
        assert_eq!(seen(&g, 5, 5, 3).len(), 49);
    }

    #[test]
    fn a_wall_is_seen_and_hides_what_is_behind_it() {
        let mut g = grid(11);
        wall(&mut g, 7, 5);
        let v = seen(&g, 5, 5, 4);
        assert!(v.contains(&at(&g, 7, 5)));
        assert!(!v.contains(&at(&g, 9, 5)));
    }

    #[test]
    fn the_map_edge_clips_the_square() {
        let g = grid(5);
        assert_eq!(seen(&g, 0, 0, 2).len(), 9);
    }

    #[test]
    fn a_viewer_inside_a_wall_still_sees_out() {
        let mut g = grid(7);
        wall(&mut g, 3, 3);
        assert_eq!(seen(&g, 3, 3, 1).len(), 9);
    }

    #[test]
    fn sight_between_floors_is_symmetric() {
        for seed in 1..=12u64 {
            let g = scattered(17, seed * 7919, 220);
            let n = 17;
            for r in [2u32, 4, 6] {
                let views: Vec<Option<HashSet<u32>>> = (0..n * n)
                    .map(|c| {
                        (!blocks(&g, c))
                            .then(|| view(&g, BlockKind::Opacity, c, r).into_iter().collect())
                    })
                    .collect();
                for a in 0..n * n {
                    let Some(va) = &views[a as usize] else {
                        continue;
                    };
                    for &b in va {
                        if let Some(vb) = &views[b as usize] {
                            assert!(
                                vb.contains(&a),
                                "seed {seed} r {r}: {a} sees {b} but not back"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn every_wall_beside_a_seen_floor_is_seen() {
        for seed in 1..=12u64 {
            let g = scattered(17, seed * 104_729, 250);
            let dims = g.dims();
            for c in 0..17 * 17 {
                if blocks(&g, c) {
                    continue;
                }
                let v: HashSet<u32> = view(&g, BlockKind::Opacity, c, 5).into_iter().collect();
                let (cx, cy, _) = dims.coords(c).unwrap();
                for &f in &v {
                    if blocks(&g, f) {
                        continue;
                    }
                    let (fx, fy, _) = dims.coords(f).unwrap();
                    for (ax, ay) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
                        let (wx, wy) = (i64::from(fx) + ax, i64::from(fy) + ay);
                        if wx < 0 || wy < 0 || wx >= 17 || wy >= 17 {
                            continue;
                        }
                        if (wx - i64::from(cx)).abs() > 5 || (wy - i64::from(cy)).abs() > 5 {
                            continue;
                        }
                        let w = dims.index(wx as u32, wy as u32, 0).unwrap();
                        if blocks(&g, w) {
                            assert!(
                                v.contains(&w),
                                "seed {seed}: wall {w} beside seen floor {f} is dark"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn no_light_through_a_diagonal_wall_seam() {
        // Walls east of and north of the viewer at (1, 1) meet at a corner: (2, 2) and beyond stay dark.
        let mut g = grid(7);
        wall(&mut g, 2, 1);
        wall(&mut g, 1, 2);
        let v = seen(&g, 1, 1, 4);
        assert!(
            !v.contains(&at(&g, 2, 2)),
            "the cell beyond the seam is dark"
        );
        assert!(
            !v.contains(&at(&g, 3, 3)),
            "light does not run on along the diagonal"
        );
    }

    #[test]
    fn moving_one_tile_in_the_open_changes_nothing_near() {
        // An open room with one pillar: a step changes visibility only behind the pillar.
        let mut g = grid(21);
        wall(&mut g, 12, 10);
        for x in 5..15u32 {
            let a = seen(&g, x, 6, 6);
            let b = seen(&g, x + 1, 6, 6);
            for c in a.symmetric_difference(&b) {
                let (px, py, _) = g.dims().coords(*c).unwrap();
                let in_both = (i64::from(px) - i64::from(x)).abs() <= 6
                    && (i64::from(px) - i64::from(x + 1)).abs() <= 6
                    && (i64::from(py) - 6).abs() <= 6;
                if in_both {
                    assert!(
                        py > 10,
                        "cell ({px},{py}) flickered stepping from {x} (only cells behind the pillar may change)"
                    );
                }
            }
        }
    }

    #[test]
    fn same_inputs_same_answer() {
        let g = scattered(17, 42, 300);
        for c in 0..17 * 17 {
            assert_eq!(
                view(&g, BlockKind::Opacity, c, 6),
                view(&g, BlockKind::Opacity, c, 6)
            );
        }
    }

    #[test]
    fn keyed_view_key_lists_floor_and_walls() {
        let mut g = grid(9);
        let c = at(&g, 4, 4);
        let door = at(&g, 5, 4);
        g.set_blocked(BlockKind::Opacity, door, Dir(0b1111)); // as DM writes a fully opaque turf
        let (shut, _) = keyed_view(&g, BlockKind::Opacity, c, 1, "0").unwrap();
        let (head, rest) = shut.split_once('|').unwrap();
        assert_eq!(head, "0");
        let (offsets, blocked) = rest.split_once('|').unwrap();
        assert_eq!(blocked, "1,0", "the wall east is the one blocked cell");
        assert!(
            offsets.starts_with("0,0,"),
            "the centre is listed first: {offsets}"
        );
        // A half block (a border object) is not a full wall.
        g.set_blocked(BlockKind::Opacity, door, Dir::EAST);
        let (half, _) = keyed_view(&g, BlockKind::Opacity, c, 1, "0").unwrap();
        assert!(
            half.ends_with('|'),
            "a half block is listed as floor: {half}"
        );
    }

    #[test]
    fn keyed_view_is_the_view_and_its_key() {
        let mut g = scattered(15, 7, 150);
        let c = at(&g, 7, 7);
        g.set_blocked(BlockKind::Opacity, c, Dir::NONE);
        let (key, cells) = keyed_view(&g, BlockKind::Opacity, c, 5, "64").unwrap();
        assert_eq!(cells, view(&g, BlockKind::Opacity, c, 5));
        assert!(
            key.starts_with("64|0,0"),
            "the margin, then the centre first: {key}"
        );
    }

    /// The same scattered 17x17 scene built once on one level, and cut in two along x = 8 with the west part
    /// moved onto level 1 at another place and joined back by a seam connection (the continuous exterior's page
    /// seam): every view from every floor reports the same cells, under the translation.
    #[test]
    fn a_view_across_a_seam_is_the_view_on_one_level_translated() {
        use crate::grid::{Endpoint, Face, FaceLink};
        let n = 17u32;
        let plain = scattered(n, 4242, 230);
        let dims = GridDims::new(40, 30, 2).unwrap();
        let mut split = Grid::new(dims);
        // East part (x >= 8) at (x + 20, y + 5) on level 0; west part (x < 8) at (x + 3, y + 9) on level 1.
        let place = |x: u32, y: u32| if x >= 8 { dims.index(x + 20, y + 5, 0).unwrap() } else { dims.index(x + 3, y + 9, 1).unwrap() };
        for y in 0..n {
            for x in 0..n {
                let mask = plain.blocked(BlockKind::Opacity, at(&plain, x, y));
                split.set_blocked(BlockKind::Opacity, place(x, y), mask);
            }
        }
        // The cells around each part on its own level are opaque storage junk: the seam must hide them.
        for y in 0..30 {
            for x in 0..40 {
                for z in 0..2 {
                    let c = dims.index(x, y, z).unwrap();
                    let inside = (0..n).any(|py| (0..n).any(|px| place(px, py) == c));
                    if !inside {
                        split.set_blocked(BlockKind::Opacity, c, Dir::ALL);
                    }
                }
            }
        }
        let links: Vec<FaceLink> = (0..n)
            .map(|y| FaceLink {
                near: Endpoint { cell: place(8, y), face: Face::West, generation: 0 },
                far: Some(Endpoint { cell: place(7, y), face: Face::East, generation: 0 }),
            })
            .collect();
        split.set_connection(5, &links, false).unwrap();
        let back: std::collections::HashMap<u32, u32> =
            (0..n).flat_map(|y| (0..n).map(move |x| (x, y))).map(|(x, y)| (place(x, y), at(&plain, x, y))).collect();
        let mut scratch = ViewScratch::default();
        let mut crossed = 0;
        for y in 0..n {
            for x in 0..n {
                if blocks(&plain, at(&plain, x, y)) {
                    continue;
                }
                for r in [3u32, 6] {
                    let expected: HashSet<u32> = view(&plain, BlockKind::Opacity, at(&plain, x, y), r).into_iter().collect();
                    let got = scratch.view(&split, BlockKind::Opacity, place(x, y), r);
                    crossed += usize::from(scratch.crossed_seam());
                    let mapped: HashSet<u32> = got.iter().filter_map(|c| back.get(c).copied()).collect();
                    // Past the scene the plain view has the map's edge and the split one storage walls: only their faces show.
                    assert!(
                        got.iter().filter(|c| !back.contains_key(c)).all(|&c| split.blocked(BlockKind::Opacity, c) == Dir::ALL),
                        "({x},{y}) r {r}: nothing but wall faces outside the scene"
                    );
                    assert_eq!(mapped, expected, "({x},{y}) r {r}");
                    let (key, cells) = scratch.keyed_view(&split, BlockKind::Opacity, place(x, y), r, "1", |_, _, _| {}).unwrap();
                    assert_eq!(cells, got);
                    assert_eq!(key.matches('|').count(), if scratch.crossed_seam() { 3 } else { 2 });
                }
            }
        }
        assert!(crossed > 0, "some views crossed the seam");
    }

    #[test]
    fn a_seam_window_reports_each_real_cell_once_with_its_offset() {
        use crate::grid::{Endpoint, Face, FaceLink};
        let dims = GridDims::new(10, 10, 2).unwrap();
        let mut g = Grid::new(dims);
        let links: Vec<FaceLink> = (0..10)
            .map(|y| FaceLink {
                near: Endpoint { cell: dims.index(0, y, 0).unwrap(), face: Face::West, generation: 0 },
                far: Some(Endpoint { cell: dims.index(9, y, 1).unwrap(), face: Face::East, generation: 0 }),
            })
            .collect();
        g.set_connection(1, &links, false).unwrap();
        let mut scratch = ViewScratch::default();
        let mut seen = Vec::new();
        let (key, cells) = scratch
            .keyed_view(&g, BlockKind::Opacity, dims.index(1, 5, 0).unwrap(), 2, "0", |dx, dy, c| seen.push((dx, dy, c)))
            .unwrap();
        assert_eq!(cells.len(), 25);
        assert_eq!(cells.iter().collect::<HashSet<_>>().len(), 25);
        assert!(seen.contains(&(-2, 0, dims.index(9, 5, 1).unwrap())));
        let section = key.rsplit('|').next().unwrap();
        let pairs: Vec<i32> = section.split(',').map(|v| v.parse().unwrap()).collect();
        assert_eq!(pairs.len(), 50);
        let listed: Vec<(i32, i32)> = pairs.chunks(2).map(|p| (p[0], p[1])).collect();
        assert_eq!(listed, seen.iter().map(|&(x, y, _)| (x, y)).collect::<Vec<_>>());
    }
}
