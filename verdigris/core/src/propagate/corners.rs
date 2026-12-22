//! Client lighting's corner layer (`code/content/lighting/lighting_smoothing.dm`): each open turf is shaded from four corner brightnesses, and
//! this is the arithmetic of it, moved off DM. DM still decides which turfs to look at (the dirty and redraw queues fill from light and opacity
//! events) and still owns the underlays it draws; this layer holds what the DM tables held:
//!
//! - the lights, as the floor model sees them ([`CornerLight`]: where the glow stands, its sprite's half width, its drawn alpha and tint, and the
//!   cells its reach covers), indexed by cell so a sample reads only the lights that reach it;
//! - the sample of every turf sampled (the light its floor is drawn with: the lights whose reach covers it, each its tint times its alpha times the
//!   sprite's falloff at the turf's centre, plus the sunlight DM hands in with the turf, clamped), exactly `client_flat_light_rgb(T)`;
//! - the tiles waiting for a redraw, and the corner levels each drawn tile was drawn from.
//!
//! A redraw works out a tile's four corners (the average of the tile and the open turfs around that corner on its own side of any wall: a
//! blocker never counts, and the diagonal only through an open orthogonal), quantises them to the levels text DM keys its shared underlays by,
//! and answers only for tiles whose underlay must change. Arithmetic is `f32` in DM's order of operations, so a sample is the number DM would
//! have worked out (to the order the lights are summed in).
//!
//! The neighbours a corner reads and a changed sample queues are the floor's neighbours: on the tile's own level, or, beside a published
//! connection (a continuous exterior page seam, a dock: [`Grid::has_ports_near`]), the cells the connection links them to, resolved as the seam
//! window resolves them ([`super::window`]), so a gradient blends across a seam exactly as it blends across floor (`continuous_space.md` step 4).
//! With no connection near a tile its neighbours are the plain coordinates, as before.
use std::collections::{HashMap, HashSet};

use super::window::SeamWindow;
use crate::grid::{BlockKind, Face, Grid, GridDims};

/// The glow sprite's falloff from its centre (`f` = 0) to its rim (`f` = 1) in 20 steps: `CLIENT_FLAT_LIGHT_PROFILE` (client_flat_light.dm).
pub const PROFILE: [f32; 21] = [
    1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.96, 0.91, 0.86, 0.8, 0.745, 0.69, 0.627, 0.565, 0.494, 0.424, 0.353, 0.267, 0.165, 0.043,
];
/// Pixels of one world tile.
pub const TILE: f32 = 32.0;
/// Levels per channel a corner is quantised to (`LIGHTING_SMOOTH_LEVEL_STEPS`).
pub const LEVEL_STEPS: f32 = 32.0;
/// A sample closer than this on every channel to the last one is no change.
pub const SAME: f32 = 0.004;
/// Every planar face blocked: a blocker (`IS_OPAQUE_TURF`, `directional_opacity == ALL_CARDINALS`).
const ALL_CARDINALS: u8 = 0b1111;

/// The falloff at `f` (`client_flat_light_profile()`).
#[must_use]
pub fn profile(f: f32) -> f32 {
    if f >= 1.0 {
        return 0.0;
    }
    let at = f.max(0.0) * 20.0;
    let low = at.floor();
    let i = low as usize;
    PROFILE[i] + (PROFILE[i + 1] - PROFILE[i]) * (at - low)
}

/// One glowing light as the floor model reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct CornerLight {
    /// The turf the glow stands on: zero-based x, y, z.
    pub x: u32,
    pub y: u32,
    pub z: u32,
    /// Half the glow sprite's width in pixels (`WORLD_ICON_SIZE / 2 - pixel_x`).
    pub half_width: f32,
    /// The glow's drawn alpha, 0..255.
    pub alpha: f32,
    /// Its tint, 0..255 a channel.
    pub tint: [f32; 3],
    /// The cells its reach covers, as offsets from (x, y).
    pub reach: Vec<(i32, i32)>,
    /// Across a seam (the sight walk read its square through a seam window, `propagate::window`): the real cell of each `reach` entry, in
    /// the same order, possibly on other levels. Empty for a light whose reach is plain offsets on its own level (every light with no seam
    /// near), which is filed and sampled exactly as before.
    pub cells: Vec<u32>,
}

/// What a redraw found for one tile.
#[derive(Clone, Debug, PartialEq)]
pub enum Redraw {
    /// Its underlay is right as it is.
    Kept,
    /// It loses its underlay (a blocker, no sample, or every corner dark).
    Undraw,
    /// It takes the underlay of these levels: the levels text and the corners' colours (south-west, south-east, north-west, north-east, red
    /// green blue each), the rows of the gradient's colour matrix.
    Draw(String, [f32; 12]),
}

/// Counters since the layer was made (DM's log line and tests).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CornerStats {
    pub samples: u64,
    pub changed: u64,
    pub dark_joined: u64,
    pub corner_reads: u64,
    pub redraws: u64,
}

/// An open tile with no sample can still pass light diagonally. Keep these
/// two facts separate when sharing reads across the four corners.
#[derive(Clone, Copy, Default)]
struct Tile {
    open: bool,
    sample: Option<[f32; 3]>,
}

/// Only valid for one drain of the redraw queue. A direct-mapped table bounds
/// scratch space even on huge maps. A prime size avoids aliasing whole rows
/// at common power-of-two grid widths. Collisions just force a fresh read.
struct RedrawWindow {
    tiles: [Option<(u32, Tile)>; 61],
}

impl RedrawWindow {
    fn read(&mut self, layer: &CornerLayer, grid: &Grid, cell: u32) -> Tile {
        let index = cell as usize % self.tiles.len();
        if let Some((id, tile)) = self.tiles[index]
            && id == cell
        {
            return tile;
        }
        let open = !CornerLayer::opaque(grid, cell);
        let tile = Tile { open, sample: if open { layer.sample(cell) } else { None } };
        self.tiles[index] = Some((cell, tile));
        tile
    }
}

/// The corner layer's state.
#[derive(Debug, Default)]
pub struct CornerLayer {
    dims: Option<GridDims>,
    lights: HashMap<u32, CornerLight>,
    /// Cell -> the lights whose reach covers it, in the order they were put.
    by_cell: HashMap<u32, Vec<u32>>,
    samples: HashMap<u32, [f32; 3]>,
    // 33^3 - 1 fits in u16. Compare numbers before formatting a new underlay key.
    levels: HashMap<u32, ([u16; 4], Box<str>)>,
    redraw: Vec<u32>,
    queued: HashSet<u32>,
    /// (light, real cell) -> the cell's offset in the light's window, for the lights whose reach crosses a seam (CornerLight::cells): what
    /// [`CornerLayer::light_at`] measures their falloff by. Derived from the lights (made again on a restore), never saved.
    seam_offsets: HashMap<(u32, u32), (i32, i32)>,
    pub stats: CornerStats,
}

type LightRow = (u32, u32, u32, u32, f32, f32, [f32; 3], Vec<(i32, i32)>, Vec<u32>);
/// A light as checkpoints before seam reaches (runtime snapshot native block versions 2 to 5) wrote it.
type LegacyLightRow = (u32, u32, u32, u32, f32, f32, [f32; 3], Vec<(i32, i32)>);
/// Serialized in the runtime checkpoint. Preserve per-cell summation order
/// and pending redraw order as both affect the next frame.
pub type CornerCheckpoint = (
    Option<(u32, u32, u32)>,
    Vec<LightRow>,
    Vec<(u32, Vec<u32>)>,
    Vec<(u32, [f32; 3])>,
    Vec<(u32, ([u16; 4], Box<str>))>,
    Vec<u32>,
);

/// [`CornerCheckpoint`] as it was before a light could reach across a seam (no `cells` per light): what the runtime's snapshots of native
/// block versions 2 to 5 hold. [`legacy_checkpoint`] reads it as a checkpoint of planar lights.
pub type LegacyCornerCheckpoint = (
    Option<(u32, u32, u32)>,
    Vec<LegacyLightRow>,
    Vec<(u32, Vec<u32>)>,
    Vec<(u32, [f32; 3])>,
    Vec<(u32, ([u16; 4], Box<str>))>,
    Vec<u32>,
);

/// A legacy checkpoint as a current one: every light planar (no seam cells), everything else as it was.
#[must_use]
pub fn legacy_checkpoint(data: LegacyCornerCheckpoint) -> CornerCheckpoint {
    let (dims, lights, cells, samples, levels, redraw) = data;
    let lights = lights
        .into_iter()
        .map(|(id, x, y, z, half_width, alpha, tint, reach)| (id, x, y, z, half_width, alpha, tint, reach, Vec::new()))
        .collect();
    (dims, lights, cells, samples, levels, redraw)
}

impl CornerLayer {
    #[must_use]
    pub fn checkpoint(&self) -> CornerCheckpoint {
        let dims = self.dims.map(|d| (d.max_x(), d.max_y(), d.max_z()));
        let mut lights: Vec<_> = self.lights.iter().map(|(&id, light)| (
            id, light.x, light.y, light.z, light.half_width, light.alpha, light.tint, light.reach.clone(), light.cells.clone(),
        )).collect();
        lights.sort_unstable_by_key(|v| v.0);
        let mut cells: Vec<_> = self.by_cell.iter().map(|(&k, v)| (k, v.clone())).collect();
        let mut samples: Vec<_> = self.samples.iter().map(|(&k, &v)| (k, v)).collect();
        let mut levels: Vec<_> = self.levels.iter().map(|(&k, v)| (k, v.clone())).collect();
        cells.sort_unstable_by_key(|v| v.0);
        samples.sort_unstable_by_key(|v| v.0);
        levels.sort_unstable_by_key(|v| v.0);
        (dims, lights, cells, samples, levels, self.redraw.clone())
    }

    pub fn from_checkpoint(data: CornerCheckpoint) -> Result<Self, &'static str> {
        let (dims, lights, cells, samples, levels, redraw) = data;
        let dims = dims.map(|(x,y,z)| GridDims::new(x,y,z).ok_or("bad lighting dimensions")).transpose()?;
        let mut layer = Self { dims, ..Self::default() };
        for (id, x, y, z, half_width, alpha, tint, reach, cells) in lights {
            if !cells.is_empty() && cells.len() != reach.len() {
                return Err("seam cells do not match the reach");
            }
            let light = CornerLight { x, y, z, half_width, alpha, tint, reach, cells };
            layer.file_seam_offsets(id, &light, true);
            if layer.lights.insert(id, light).is_some() {
                return Err("duplicate light");
            }
        }
        for (cell, ids) in cells {
            if ids.iter().any(|id| !layer.lights.contains_key(id)) {
                return Err("missing light for cell");
            }
            layer.by_cell.insert(cell, ids);
        }
        layer.samples.extend(samples);
        layer.levels.extend(levels);
        layer.queued.extend(redraw.iter().copied());
        layer.redraw = redraw;
        Ok(layer)
    }

    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Follows the grid's size: a layer made for other dimensions forgets its samples, levels and queue (their cells are other turfs now) and
    /// files its lights again. TRUE when it had to.
    pub fn fit(&mut self, dims: GridDims) -> bool {
        if self.dims == Some(dims) {
            return false;
        }
        // A level added (an expedition z) leaves every cell's index as it was: only a new plane size moves them.
        let same_plane = self.dims.is_some_and(|d| d.max_x() == dims.max_x() && d.max_y() == dims.max_y());
        let had = self.dims.is_some();
        self.dims = Some(dims);
        if same_plane {
            return false;
        }
        self.samples.clear();
        self.levels.clear();
        self.redraw.clear();
        self.queued.clear();
        self.by_cell.clear();
        self.seam_offsets.clear();
        let ids: Vec<u32> = self.lights.keys().copied().collect();
        for id in ids {
            self.index(id, true);
        }
        had
    }

    fn cell(&self, x: i64, y: i64, z: u32) -> Option<u32> {
        let dims = self.dims?;
        if x < 0 || y < 0 {
            return None;
        }
        dims.index(x as u32, y as u32, z)
    }

    /// Files (or forgets) the window offset of every real cell of a light whose reach crosses a seam.
    fn file_seam_offsets(&mut self, id: u32, light: &CornerLight, on: bool) {
        for (cell, offset) in light.cells.iter().zip(&light.reach) {
            if on {
                self.seam_offsets.insert((id, *cell), *offset);
            } else {
                self.seam_offsets.remove(&(id, *cell));
            }
        }
    }

    fn index(&mut self, id: u32, on: bool) {
        let Some(light) = self.lights.get(&id) else {
            return;
        };
        let cells: Vec<u32> = if light.cells.is_empty() {
            light
                .reach
                .iter()
                .filter_map(|(dx, dy)| self.cell(i64::from(light.x) + i64::from(*dx), i64::from(light.y) + i64::from(*dy), light.z))
                .collect()
        } else {
            let light = light.clone();
            self.file_seam_offsets(id, &light, on);
            light.cells
        };
        for cell in cells {
            if on {
                let ids = self.by_cell.entry(cell).or_default();
                if !ids.contains(&id) {
                    ids.push(id);
                }
            } else if let Some(ids) = self.by_cell.get_mut(&cell) {
                ids.retain(|i| *i != id);
                if ids.is_empty() {
                    self.by_cell.remove(&cell);
                }
            }
        }
    }

    /// Puts light `id` as it glows now (it glows, moved, changed or its reach was cut again).
    pub fn put_light(&mut self, id: u32, light: CornerLight) {
        if self.lights.get(&id) == Some(&light) {
            return;
        }
        self.index(id, false);
        self.lights.insert(id, light);
        self.index(id, true);
    }

    /// Light `id` stopped glowing.
    pub fn drop_light(&mut self, id: u32) {
        self.index(id, false);
        self.lights.remove(&id);
    }

    #[must_use]
    pub fn light_count(&self) -> usize {
        self.lights.len()
    }

    /// Forgets every sample, level and queued redraw (client lighting off); the lights stay (each goes with its own glow).
    pub fn clear(&mut self) {
        self.samples.clear();
        self.levels.clear();
        self.redraw.clear();
        self.queued.clear();
    }

    /// The light the floor of `cell` is drawn with, red green blue 0..1 (`client_flat_light_rgb(T)` times the stair `scale`, clamped). `sun` is the
    /// sunlight on the turf (red green blue 0..1, `turf.sun_light()`), added to the lights before the clamp.
    #[must_use]
    pub fn light_at(&self, cell: u32, scale: f32, sun: [f32; 3]) -> [f32; 3] {
        let Some((tx, ty, tz)) = self.dims.and_then(|d| d.coords(cell)) else {
            return [0.0; 3];
        };
        let (mut red, mut green, mut blue) = (0.0f32, 0.0f32, 0.0f32);
        for id in self.by_cell.get(&cell).map(Vec::as_slice).unwrap_or_default() {
            let Some(light) = self.lights.get(id) else {
                continue;
            };
            let (dx, dy) = if light.cells.is_empty() {
                if light.z != tz {
                    continue;
                }
                ((i64::from(tx) - i64::from(light.x)) as f32, (i64::from(ty) - i64::from(light.y)) as f32)
            } else {
                // Across a seam the falloff is by the cell's place in the light's window, wherever its level is.
                let Some(&(ox, oy)) = self.seam_offsets.get(&(*id, cell)) else {
                    continue;
                };
                (ox as f32, oy as f32)
            };
            let half_width = light.half_width;
            if (dx * dx + dy * dy) * (TILE * TILE) >= half_width * half_width {
                continue;
            }
            let strength = profile((dx * dx + dy * dy).sqrt() * TILE / half_width) * light.alpha / 255.0;
            if strength <= 0.0 {
                continue;
            }
            red += strength * light.tint[0] / 255.0;
            green += strength * light.tint[1] / 255.0;
            blue += strength * light.tint[2] / 255.0;
        }
        let rgb = [(red + sun[0]).min(1.0), (green + sun[1]).min(1.0), (blue + sun[2]).min(1.0)];
        if scale == 1.0 {
            return rgb;
        }
        [(rgb[0] * scale).min(1.0), (rgb[1] * scale).min(1.0), (rgb[2] * scale).min(1.0)]
    }

    /// The sample `cell` holds, if any.
    #[must_use]
    pub fn sample(&self, cell: u32) -> Option<[f32; 3]> {
        self.samples.get(&cell).copied()
    }

    /// The levels `cell` was last drawn from, if it carries an underlay.
    #[must_use]
    pub fn levels(&self, cell: u32) -> Option<&str> {
        self.levels.get(&cell).map(|(_, text)| text.as_ref())
    }

    /// Takes a fresh sample of `cell` (`input` None: a blocker or a turf outside dynamic lighting, which has none; else its stair scale and the
    /// sunlight on it) and queues the nine tiles it can touch when it changed. TRUE when it changed.
    pub fn take_sample(&mut self, grid: &Grid, cell: u32, input: Option<(f32, [f32; 3])>) -> bool {
        self.stats.samples += 1;
        let old = self.samples.get(&cell).copied();
        let new = input.map(|(scale, sun)| self.light_at(cell, scale, sun));
        match (old, new) {
            (None, None) => return false,
            (Some(o), Some(n)) if (0..3).all(|c| (n[c] - o[c]).abs() < SAME) => return false,
            _ => {}
        }
        self.stats.changed += 1;
        match new {
            Some(n) => {
                self.samples.insert(cell, n);
            }
            None => {
                self.samples.remove(&cell);
            }
        }
        if old.is_none() && new == Some([0.0; 3]) && !self.lit_near(grid, cell) {
            // An unlit open turf joining a neighbourhood with no light in it (most of a map at boot): every corner it touches is dark with its
            // sample and without it, so no tile is drawn differently and none is queued.
            self.stats.dark_joined += 1;
            return true;
        }
        self.queue_around(grid, cell);
        true
    }

    /// The tile `dx`, `dy` (each -1, 0 or 1) from `cell` as the floor meets it. `seamed` is `grid.has_ports_near(cell, 1)`: false, the plain
    /// coordinate on `cell`'s level; true, each step through [`Grid::link`] (across a seam the linked cell, a displaced backing neighbour never),
    /// the y step first and then x as the seam window's walk reaches a diagonal, the other order when that one does not resolve; a link that is
    /// not a translation (a rotated dock) is not followed. `None` off the grid or where nothing is linked.
    fn around(&self, grid: &Grid, seamed: bool, cell: u32, dx: i64, dy: i64) -> Option<u32> {
        if !seamed {
            let (x, y, z) = self.dims?.coords(cell)?;
            return self.cell(i64::from(x) + dx, i64::from(y) + dy, z);
        }
        let step = |from: u32, d: i64, positive: Face, negative: Face| -> Option<u32> {
            if d == 0 {
                return Some(from);
            }
            let face = if d > 0 { positive } else { negative };
            let (next, back) = grid.link(from, face)?;
            (back == face.opposite()).then_some(next)
        };
        let y_first = step(cell, dy, Face::North, Face::South).and_then(|c| step(c, dx, Face::East, Face::West));
        if y_first.is_some() || dx == 0 || dy == 0 {
            return y_first;
        }
        step(cell, dx, Face::East, Face::West).and_then(|c| step(c, dy, Face::North, Face::South))
    }

    fn queue_around(&mut self, grid: &Grid, cell: u32) {
        if self.dims.and_then(|d| d.coords(cell)).is_none() {
            return;
        }
        let seamed = grid.has_ports_near(cell, 1);
        let mut found = [None; 9];
        for (i, (dx, dy)) in (-1i64..=1).flat_map(|dy| (-1i64..=1).map(move |dx| (dx, dy))).enumerate() {
            found[i] = self.around(grid, seamed, cell, dx, dy);
        }
        for n in found.into_iter().flatten() {
            self.queue_redraw(n);
        }
    }

    /// Whether any turf within two of `cell` (through a seam beside it: a seam window of radius 2) has a sample with some light in it.
    fn lit_near(&self, grid: &Grid, cell: u32) -> bool {
        let Some((x, y, z)) = self.dims.and_then(|d| d.coords(cell)) else {
            return false;
        };
        let lit = |n: u32| self.samples.get(&n).is_some_and(|s| s[0] > 0.0 || s[1] > 0.0 || s[2] > 0.0);
        if grid.has_ports_near(cell, 2) {
            let mut window = SeamWindow::new();
            window.build(grid, cell, 2);
            return (-2i64..=2).any(|dy| (-2i64..=2).any(|dx| window.at(dx, dy).is_some_and(lit)));
        }
        for dy in -2i64..=2 {
            for dx in -2i64..=2 {
                let Some(n) = self.cell(i64::from(x) + dx, i64::from(y) + dy, z) else {
                    continue;
                };
                if let Some(s) = self.samples.get(&n)
                    && (s[0] > 0.0 || s[1] > 0.0 || s[2] > 0.0)
                {
                    return true;
                }
            }
        }
        false
    }

    /// Queues `cell` for a redraw (once).
    pub fn queue_redraw(&mut self, cell: u32) {
        if self.queued.insert(cell) {
            self.redraw.push(cell);
        }
    }

    #[must_use]
    pub fn redraw_len(&self) -> usize {
        self.redraw.len()
    }

    #[must_use]
    pub fn redraw_queued(&self, cell: u32) -> bool {
        self.queued.contains(&cell)
    }

    /// Takes the next tile to redraw (the last queued first, as DM's queue did).
    pub fn next_redraw(&mut self) -> Option<u32> {
        let cell = self.redraw.pop()?;
        self.queued.remove(&cell);
        Some(cell)
    }

    fn opaque(grid: &Grid, cell: u32) -> bool {
        grid.blocked(BlockKind::Opacity, cell).0 & ALL_CARDINALS == ALL_CARDINALS
    }

    /// The corner of tile `cell` towards (`sx`, `sy`) (each -1 or 1), red green blue: `lighting_smooth_vertex()`. `None` when the tile has no sample.
    pub fn vertex(&mut self, grid: &Grid, cell: u32, sx: i64, sy: i64) -> Option<[f32; 3]> {
        let own = self.samples.get(&cell).copied()?;
        self.dims?.coords(cell)?;
        let seamed = grid.has_ports_near(cell, 1);
        let (mut red, mut green, mut blue) = (own[0], own[1], own[2]);
        let mut n = 1.0f32;
        let side_x = self.around(grid, seamed, cell, sx, 0);
        let side_y = self.around(grid, seamed, cell, 0, sy);
        let diagonal = self.around(grid, seamed, cell, sx, sy);
        let open_x = side_x.is_some_and(|c| !Self::opaque(grid, c));
        let open_y = side_y.is_some_and(|c| !Self::opaque(grid, c));
        let mut add = |c: Option<u32>| {
            if let Some(s) = c.and_then(|c| self.samples.get(&c)) {
                red += s[0];
                green += s[1];
                blue += s[2];
                n += 1.0;
            }
        };
        if open_x {
            add(side_x);
        }
        if open_y {
            add(side_y);
        }
        if open_x || open_y {
            if diagonal.is_some_and(|c| !Self::opaque(grid, c)) {
                add(diagonal);
            }
        }
        self.stats.corner_reads += 1;
        Some([(red / n).clamp(0.0, 1.0), (green / n).clamp(0.0, 1.0), (blue / n).clamp(0.0, 1.0)])
    }

    /// Drain a bounded batch in queue order. No samples or opacity can change
    /// during this call. Only changed underlays cross the host boundary.
    #[must_use]
    pub fn redraw_batch(&mut self, grid: &Grid, max: usize) -> (usize, Vec<(u32, Redraw)>) {
        let mut window = RedrawWindow { tiles: [None; 61] };
        let mut changes = Vec::new();
        let taken = max.min(self.redraw.len());
        for _ in 0..taken {
            let cell = self.next_redraw().expect("bounded by redraw length");
            self.stats.redraws += 1;
            let result = match self.batch_corners(grid, cell, &mut window) {
                Some([sw, se, nw, ne]) => {
                    self.stats.corner_reads += 4;
                    self.compose(cell, sw, se, nw, ne)
                }
                None => self.undraw(cell),
            };
            if !matches!(result, Redraw::Kept) {
                changes.push((cell, result));
            }
        }
        (taken, changes)
    }

    fn batch_corners(&self, grid: &Grid, cell: u32, window: &mut RedrawWindow) -> Option<[[f32; 3]; 4]> {
        let own = window.read(self, grid, cell).sample?;
        self.dims?.coords(cell)?;
        let seamed = grid.has_ports_near(cell, 1);
        let mut read = |dx, dy| {
            self.around(grid, seamed, cell, dx, dy)
                .map(|id| window.read(self, grid, id))
                .unwrap_or_default()
        };
        let (west, east, south, north) = (read(-1, 0), read(1, 0), read(0, -1), read(0, 1));
        let mut corner = |side_x: Tile, side_y: Tile, dx, dy| {
            let diagonal = if side_x.open || side_y.open { read(dx, dy).sample } else { None };
            let mut rgb = own;
            let mut n = 1.0f32;
            // Preserve the exact scalar order, including at quantisation boundaries.
            for sample in [side_x.sample, side_y.sample, diagonal].into_iter().flatten() {
                rgb[0] += sample[0];
                rgb[1] += sample[1];
                rgb[2] += sample[2];
                n += 1.0;
            }
            rgb.map(|v| (v / n).clamp(0.0, 1.0))
        };
        Some([
            corner(west, south, -1, -1),
            corner(east, south, 1, -1),
            corner(west, north, -1, 1),
            corner(east, north, 1, 1),
        ])
    }

    /// Redraws tile `cell`: `lighting_smooth_draw()`. The levels it is drawn at are kept, so the next redraw at the same levels is [`Redraw::Kept`].
    pub fn redraw_tile(&mut self, grid: &Grid, cell: u32) -> Redraw {
        self.stats.redraws += 1;
        let has_own = !Self::opaque(grid, cell) && self.samples.contains_key(&cell);
        if !has_own {
            return self.undraw(cell);
        }
        let (Some(sw), Some(se), Some(nw), Some(ne)) = (
            self.vertex(grid, cell, -1, -1),
            self.vertex(grid, cell, 1, -1),
            self.vertex(grid, cell, -1, 1),
            self.vertex(grid, cell, 1, 1),
        ) else {
            return self.undraw(cell);
        };
        self.compose(cell, sw, se, nw, ne)
    }

    fn compose(&mut self, cell: u32, sw: [f32; 3], se: [f32; 3], nw: [f32; 3], ne: [f32; 3]) -> Redraw {
        let level = |c: [f32; 3]| -> u16 {
            let radix = LEVEL_STEPS as i64 + 1;
            let q = |v: f32| (v * LEVEL_STEPS).floor() as i64;
            (q(c[0]) * radix * radix + q(c[1]) * radix + q(c[2])) as u16
        };
        let key = [level(sw), level(se), level(nw), level(ne)];
        if self.levels.get(&cell).is_some_and(|(old, _)| *old == key) {
            return Redraw::Kept;
        }
        let sum: f32 = sw.iter().chain(&se).chain(&nw).chain(&ne).sum();
        if !(sum >= 0.01) {
            return self.undraw(cell);
        }
        let [a, b, c, d] = key;
        let text = format!("{a},{b},{c},{d}");
        self.levels.insert(cell, (key, text.as_str().into()));
        Redraw::Draw(
            text,
            [sw[0], sw[1], sw[2], se[0], se[1], se[2], nw[0], nw[1], nw[2], ne[0], ne[1], ne[2]],
        )
    }

    fn undraw(&mut self, cell: u32) -> Redraw {
        if self.levels.remove(&cell).is_some() {
            Redraw::Undraw
        } else {
            Redraw::Kept
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::Dir;

    const NO_SUN: [f32; 3] = [0.0; 3];

    fn setup(n: u32) -> (Grid, CornerLayer) {
        let dims = GridDims::new(n, n, 1).expect("dims");
        let mut layer = CornerLayer::new();
        layer.fit(dims);
        (Grid::new(dims), layer)
    }

    fn at(g: &Grid, x: u32, y: u32) -> u32 {
        g.dims().index(x, y, 0).unwrap()
    }

    fn lamp(x: u32, y: u32, r: i32) -> CornerLight {
        let mut reach = Vec::new();
        for dy in -r..=r {
            for dx in -r..=r {
                reach.push((dx, dy));
            }
        }
        CornerLight {
            x,
            y,
            z: 0,
            half_width: 16.0 + 64.0, // a range 3 sprite: 160 px across
            alpha: 255.0,
            tint: [255.0, 255.0, 255.0],
            reach,
            cells: Vec::new(),
        }
    }

    /// A lamp on level 0 beside a seam lights the cells past it on level 1 by their place in its window, as a lamp on one level lights the same
    /// offsets; dropping it clears both levels; a checkpoint keeps it; a legacy checkpoint reads as planar lights.
    #[test]
    fn a_seam_light_lights_the_linked_level_by_window_offset() {
        let dims = GridDims::new(16, 16, 2).unwrap();
        let mut layer = CornerLayer::new();
        layer.fit(dims);
        let plain = lamp(8, 8, 3);
        // The same reach, its west half (dx < -1) standing on level 1 shifted to x + 5, y - 2.
        let cells: Vec<u32> = plain
            .reach
            .iter()
            .map(|&(dx, dy)| {
                let (x, y) = (8 + dx, 8 + dy);
                if dx < -1 { dims.index((x + 5) as u32, (y - 2) as u32, 1).unwrap() } else { dims.index(x as u32, y as u32, 0).unwrap() }
            })
            .collect();
        let far = dims.index(8 - 2 + 5, 8 - 2, 1).unwrap(); // offset (-2, 0)
        let near_twin = dims.index(8 - 2, 8, 0).unwrap();
        layer.put_light(1, CornerLight { cells: cells.clone(), ..plain.clone() });
        let mut reference = CornerLayer::new();
        reference.fit(dims);
        reference.put_light(1, plain.clone());
        let expect = reference.light_at(near_twin, 1.0, NO_SUN);
        assert!(expect[0] > 0.0);
        assert_eq!(layer.light_at(far, 1.0, NO_SUN), expect, "the far cell takes the falloff of its offset");
        assert_eq!(layer.light_at(near_twin, 1.0, NO_SUN), [0.0; 3], "the backing cell the seam displaced is not lit");
        let copy = CornerLayer::from_checkpoint(layer.checkpoint()).unwrap();
        assert_eq!(copy.light_at(far, 1.0, NO_SUN), expect, "a checkpoint keeps the seam reach");
        layer.drop_light(1);
        assert_eq!(layer.light_at(far, 1.0, NO_SUN), [0.0; 3]);
        assert!(layer.seam_offsets.is_empty());
        let (d, lights, by_cell, samples, levels, redraw) = reference.checkpoint();
        let legacy = (d, lights.into_iter().map(|l| (l.0, l.1, l.2, l.3, l.4, l.5, l.6, l.7)).collect(), by_cell, samples, levels, redraw);
        let back = CornerLayer::from_checkpoint(legacy_checkpoint(legacy)).unwrap();
        assert_eq!(back.light_at(near_twin, 1.0, NO_SUN), expect);
    }

    /// Beside a seam a corner averages the tiles past it exactly as one level averages the same samples, the backing neighbours the seam
    /// displaced never count (however bright), the batch draws the tiles there as the plain plane does, and a sample changing past the seam
    /// queues the tiles on this side of it.
    #[test]
    fn a_corner_blends_across_a_seam_as_across_floor() {
        use crate::grid::{Endpoint, FaceLink};
        let dims = GridDims::new(16, 16, 2).unwrap();
        let mut g = Grid::new(dims);
        // Level 0's x 4 meets level 1's x 10 across its west face: the plane's x p is level 0's x 4 + p, or level 1's x 11 + p west of it.
        let links: Vec<FaceLink> = (0..16)
            .map(|y| FaceLink {
                near: Endpoint { cell: dims.index(4, y, 0).unwrap(), face: Face::West, generation: 0 },
                far: Some(Endpoint { cell: dims.index(10, y, 1).unwrap(), face: Face::East, generation: 0 }),
            })
            .collect();
        g.set_connection(1, &links, false).unwrap();
        let plane = |p: i64, y: u32| if p < 0 { dims.index((11 + p) as u32, y, 1) } else { dims.index((4 + p) as u32, y, 0) }.unwrap();
        let flat_dims = GridDims::new(32, 16, 1).unwrap();
        let flat_g = Grid::new(flat_dims);
        let flat_at = |p: i64, y: u32| flat_dims.index((16 + p) as u32, y, 0).unwrap();
        let (mut layer, mut flat) = (CornerLayer::new(), CornerLayer::new());
        layer.fit(dims);
        flat.fit(flat_dims);
        for y in 0..16u32 {
            for p in -4i64..4 {
                let v = [(p + 5) as f32 / 9.0, y as f32 / 16.0, 0.25];
                layer.samples.insert(plane(p, y), v);
                flat.samples.insert(flat_at(p, y), v);
            }
            // The displaced backing neighbours: bright, and never read.
            layer.samples.insert(dims.index(3, y, 0).unwrap(), [1.0; 3]);
            layer.samples.insert(dims.index(11, y, 1).unwrap(), [1.0; 3]);
        }
        for y in 1..15u32 {
            for p in -3i64..3 {
                for (sx, sy) in [(-1, -1), (1, -1), (-1, 1), (1, 1)] {
                    assert_eq!(
                        layer.vertex(&g, plane(p, y), sx, sy),
                        flat.vertex(&flat_g, flat_at(p, y), sx, sy),
                        "plane x {p}, y {y}, corner {sx},{sy}"
                    );
                }
            }
        }
        for p in -3i64..3 {
            layer.queue_redraw(plane(p, 7));
            flat.queue_redraw(flat_at(p, 7));
        }
        let drawn = |rows: Vec<(u32, Redraw)>| rows.into_iter().map(|(_, r)| r).collect::<Vec<_>>();
        assert_eq!(drawn(layer.redraw_batch(&g, usize::MAX).1), drawn(flat.redraw_batch(&flat_g, usize::MAX).1), "the batch draws the seam row as the plane");
        // A sample changing on level 1's x 10 (the plane's x -1) queues level 0's x 4 beside it, not the displaced x 3.
        assert!(layer.take_sample(&g, plane(-1, 7), Some((1.0, NO_SUN))));
        for y in 6..=8 {
            assert!(layer.redraw_queued(plane(0, y)), "the tile past the seam at y {y} is queued");
        }
        assert!(!layer.redraw_queued(dims.index(11, 7, 1).unwrap()), "the displaced neighbour is not");
        // With no connection the same cells are plain neighbours again.
        g.set_connection(1, &[], false).unwrap();
        let alone = layer.vertex(&g, plane(0, 7), -1, 1).unwrap();
        let mut expect = layer.sample(plane(0, 7)).unwrap();
        let mut n = 1.0;
        for c in [dims.index(3, 7, 0).unwrap(), dims.index(4, 8, 0).unwrap(), dims.index(3, 8, 0).unwrap()] {
            let s = layer.sample(c).unwrap();
            for k in 0..3 {
                expect[k] += s[k];
            }
            n += 1.0;
        }
        assert_eq!(alone, expect.map(|v| (v / n).clamp(0.0, 1.0)), "unlinked, the backing neighbours are the corner's again");
    }

    #[test]
    fn profile_matches_the_dm_table() {
        assert_eq!(profile(0.0), 1.0);
        assert_eq!(profile(1.0), 0.0);
        assert!((profile(0.375) - 0.935).abs() < 1e-6, "f 0.375 is step 7.5, halfway from 0.96 to 0.91: {}", profile(0.375));
        assert!((profile(0.35) - 0.96).abs() < 1e-6);
        assert!((profile(0.975) - (0.165 + (0.043 - 0.165) * 0.5)).abs() < 1e-5);
    }

    #[test]
    fn a_light_lights_its_reach_and_falls_off() {
        let (_g, mut layer) = setup(16);
        layer.put_light(1, lamp(8, 8, 3));
        let dims = GridDims::new(16, 16, 1).unwrap();
        let centre = layer.light_at(dims.index(8, 8, 0).unwrap(), 1.0, NO_SUN);
        assert_eq!(centre, [1.0, 1.0, 1.0]);
        let two = layer.light_at(dims.index(10, 8, 0).unwrap(), 1.0, NO_SUN);
        let expect = profile(2.0 * 32.0 / 80.0);
        assert!((two[0] - expect).abs() < 1e-6, "{two:?} against {expect}");
        let outside = layer.light_at(dims.index(14, 8, 0).unwrap(), 1.0, NO_SUN);
        assert_eq!(outside, [0.0; 3], "past the reach there is no light");
        layer.drop_light(1);
        assert_eq!(layer.light_at(dims.index(8, 8, 0).unwrap(), 1.0, NO_SUN), [0.0; 3]);
    }

    #[test]
    fn a_stair_scales_and_clamps() {
        let (_g, mut layer) = setup(16);
        layer.put_light(1, lamp(8, 8, 3));
        let dims = GridDims::new(16, 16, 1).unwrap();
        let cell = dims.index(10, 8, 0).unwrap();
        let floor = layer.light_at(cell, 1.0, NO_SUN);
        let up = layer.light_at(cell, 1.3, NO_SUN);
        assert!((up[0] - (floor[0] * 1.3).min(1.0)).abs() < 1e-6);
        assert_eq!(layer.light_at(dims.index(8, 8, 0).unwrap(), 1.3, NO_SUN), [1.0; 3]);
    }

    #[test]
    fn sunlight_adds_to_the_lights_before_the_clamp_and_a_sun_change_is_a_new_sample() {
        let (g, mut layer) = setup(16);
        layer.put_light(1, lamp(8, 8, 3));
        let dims = GridDims::new(16, 16, 1).unwrap();
        let sun = [0.5, 0.25, 0.0];
        let dark = dims.index(1, 1, 0).unwrap();
        assert_eq!(layer.light_at(dark, 1.0, sun), sun, "an unlit outdoor turf takes the sun alone");
        let two = dims.index(10, 8, 0).unwrap();
        let lit = layer.light_at(two, 1.0, NO_SUN);
        let both = layer.light_at(two, 1.0, sun);
        for c in 0..3 {
            assert!((both[c] - (lit[c] + sun[c]).min(1.0)).abs() < 1e-6, "channel {c}: {both:?} from {lit:?} and {sun:?}");
        }
        let stair = layer.light_at(dark, 1.3, sun);
        assert!((stair[0] - 0.65).abs() < 1e-6, "a stair scales the sun with the rest: {stair:?}");
        assert!(layer.take_sample(&g, dark, Some((1.0, sun))), "the sun coming up is a change");
        assert!(!layer.take_sample(&g, dark, Some((1.0, sun))), "the same sun is none");
        assert!(layer.take_sample(&g, dark, Some((1.0, NO_SUN))), "the sun going down is a change");
    }

    #[test]
    fn a_dark_join_queues_nothing_and_a_lit_one_queues_nine() {
        let (g, mut layer) = setup(16);
        let cell = at(&g, 3, 3);
        assert!(layer.take_sample(&g, cell, Some((1.0, NO_SUN))));
        assert_eq!(layer.stats.dark_joined, 1);
        assert_eq!(layer.redraw_len(), 0);
        assert!(!layer.take_sample(&g, cell, Some((1.0, NO_SUN))), "the same sample again is no change");
        layer.put_light(1, lamp(3, 3, 2));
        assert!(layer.take_sample(&g, cell, Some((1.0, NO_SUN))));
        assert_eq!(layer.redraw_len(), 9);
        assert!(layer.take_sample(&g, cell, None), "becoming a blocker is a change");
        assert_eq!(layer.sample(cell), None);
    }

    #[test]
    fn corners_average_open_turfs_on_their_side_of_a_wall() {
        let (mut g, mut layer) = setup(16);
        layer.put_light(1, lamp(5, 5, 4));
        for y in 0..16 {
            for x in 0..16 {
                let c = at(&g, x, y);
                layer.take_sample(&g, c, Some((1.0, NO_SUN)));
            }
        }
        let tile = at(&g, 5, 5);
        let ne = layer.vertex(&g, tile, 1, 1).unwrap();
        let samples: Vec<f32> = [(5, 5), (6, 5), (5, 6), (6, 6)].iter().map(|(x, y)| layer.sample(at(&g, *x, *y)).unwrap()[0]).collect();
        let mean = samples.iter().sum::<f32>() / 4.0;
        assert!((ne[0] - mean).abs() < 1e-6);
        // A wall east and north: the corner takes the tile alone, and the diagonal does not count.
        for c in [at(&g, 6, 5), at(&g, 5, 6)] {
            g.set_blocked(BlockKind::Opacity, c, Dir(0b1111));
        }
        let walled = layer.vertex(&g, tile, 1, 1).unwrap();
        assert_eq!(walled, layer.sample(tile).unwrap());
    }

    #[test]
    fn checkpoint_keeps_light_order_and_redraw_progress() {
        let (g, mut layer) = setup(16);
        for id in [3, 1, 2] {
            layer.put_light(id, lamp(5, 5, 3));
        }
        let cell = at(&g, 5, 5);
        layer.take_sample(&g, cell, Some((1.0, NO_SUN)));
        layer.redraw_tile(&g, cell);
        let mut copy = CornerLayer::from_checkpoint(layer.checkpoint()).unwrap();
        assert_eq!(copy.checkpoint(), layer.checkpoint());
        assert_eq!(copy.queued, layer.queued);
        assert_eq!(copy.redraw_tile(&g, cell), Redraw::Kept);
        copy.drop_light(1);
        layer.drop_light(1);
        assert_eq!(copy.checkpoint(), layer.checkpoint());
    }

    #[test]
    fn redraws_draw_keep_and_undraw() {
        let (mut g, mut layer) = setup(16);
        layer.put_light(1, lamp(5, 5, 3));
        for y in 0..16 {
            for x in 0..16 {
                let c = at(&g, x, y);
                layer.take_sample(&g, c, Some((1.0, NO_SUN)));
            }
        }
        let tile = at(&g, 5, 5);
        let Redraw::Draw(levels, m) = layer.redraw_tile(&g, tile) else {
            panic!("a lit tile draws");
        };
        let q = |v: f32| (v * 32.0).floor() as i64;
        let corner = |k: usize| q(m[k]) * 33 * 33 + q(m[k + 1]) * 33 + q(m[k + 2]);
        assert_eq!(levels, format!("{},{},{},{}", corner(0), corner(3), corner(6), corner(9)));
        assert!(m[0] > 0.5 && m[0] < 1.0, "the corner beside the light averages four lit turfs: {}", m[0]);
        assert_eq!(layer.redraw_tile(&g, tile), Redraw::Kept, "the same levels keep the underlay");
        g.set_blocked(BlockKind::Opacity, tile, Dir(0b1111));
        assert_eq!(layer.redraw_tile(&g, tile), Redraw::Undraw, "a blocker loses its underlay");
        assert_eq!(layer.redraw_tile(&g, tile), Redraw::Kept, "and has nothing to lose after");
        let far = at(&g, 15, 15);
        assert_eq!(layer.redraw_tile(&g, far), Redraw::Kept, "a dark tile with no underlay stays as it is");
    }

    #[test]
    fn batched_redraw_matches_scalar_across_edits_and_budget_boundaries() {
        // Width 61 deliberately makes vertical neighbors collide in the scratch table.
        let (mut grid, mut batch) = setup(61);
        let (_, mut scalar) = setup(61);
        for pass in 0..4 {
            for y in 0..9 {
                for x in 0..61 {
                    let cell = at(&grid, x, y);
                    let seed = (x * 19 + y * 37 + pass * 5) % 31;
                    let mask = match seed {
                        0..=4 => 15,
                        5..=8 => 3,
                        _ => 0,
                    };
                    grid.set_blocked(BlockKind::Opacity, cell, Dir(mask));
                    let input = match seed {
                        9..=12 => None, // open, missing sample
                        13..=17 => Some((1.0, NO_SUN)),
                        _ => Some((1.0, [seed as f32 / 31.0, 0.234567, 0.876543])),
                    };
                    for layer in [&mut batch, &mut scalar] {
                        layer.take_sample(&grid, cell, input);
                        layer.queue_redraw(cell);
                        layer.queue_redraw(cell);
                    }
                }
            }
            for limit in [0, 1, 8, 35, usize::MAX] {
                let mut expected = Vec::new();
                let mut count = 0;
                while count < limit {
                    let Some(cell) = scalar.next_redraw() else { break };
                    count += 1;
                    let result = scalar.redraw_tile(&grid, cell);
                    if result != Redraw::Kept {
                        expected.push((cell, result));
                    }
                }
                assert_eq!(batch.redraw_batch(&grid, limit), (count, expected));
                assert_eq!(batch.stats, scalar.stats);
                assert_eq!(batch.levels, scalar.levels);
                assert_eq!(batch.redraw, scalar.redraw);
                assert_eq!(batch.queued, scalar.queued);
            }
            assert_eq!(batch.redraw_len(), 0);
        }
    }

    #[test]
    fn redraw_batch_observes_opacity_and_sample_changes_between_calls() {
        let (mut g, mut layer) = setup(5);
        let center = at(&g, 2, 2);
        let diagonal = at(&g, 3, 3);
        layer.take_sample(&g, center, Some((1.0, NO_SUN)));
        layer.take_sample(&g, diagonal, Some((1.0, [1.0; 3])));
        let (_, changes) = layer.redraw_batch(&g, usize::MAX);
        assert!(changes.contains(&(center, Redraw::Draw("0,0,0,17968".into(), [
            0., 0., 0., 0., 0., 0., 0., 0., 0., 0.5, 0.5, 0.5,
        ]))));
        for side in [at(&g, 3, 2), at(&g, 2, 3)] {
            g.set_blocked(BlockKind::Opacity, side, Dir(15));
        }
        layer.queue_redraw(center);
        assert_eq!(layer.redraw_batch(&g, 1), (1, vec![(center, Redraw::Undraw)]));
        layer.take_sample(&g, center, Some((1.0, [0.5; 3])));
        let (_, changes) = layer.redraw_batch(&g, usize::MAX);
        assert!(changes.iter().any(|(cell, op)| *cell == center && matches!(op, Redraw::Draw(_, _))));
        layer.queue_redraw(center);
        assert_eq!(layer.redraw_batch(&g, 1), (1, vec![]));
    }

    #[test]
    fn a_new_size_files_the_lights_again() {
        let (g, mut layer) = setup(16);
        layer.put_light(1, lamp(5, 5, 2));
        layer.take_sample(&g, GridDims::new(16, 16, 1).unwrap().index(5, 5, 0).unwrap(), Some((1.0, NO_SUN)));
        assert!(!layer.fit(GridDims::new(16, 16, 3).unwrap()), "a level added keeps the samples");
        assert!(layer.sample(GridDims::new(16, 16, 3).unwrap().index(5, 5, 0).unwrap()).is_some());
        let dims = GridDims::new(20, 20, 2).unwrap();
        assert!(layer.fit(dims));
        assert!(layer.light_at(dims.index(5, 5, 0).unwrap(), 1.0, NO_SUN)[0] > 0.9);
    }
}
