//! Sight: `view()`, `oview()`, `viewers()`, `oviewers()`, `hearers()`, `ohearers()` and the order of `range()`/`orange()`.
//!
//! One kernel, [`World::visible_turfs`], computes which turfs of a box around an eye are visible; every built-in reads its
//! result. The rule was fitted to DreamDaemon 516.1687 goldens (sight corpus `runtime/conformance/sight`, `sight_golden.txt`;
//! the derivation is `runtime/docs/sight.md`). It is the algorithm Lummox JR described on the BYOND forum (post 2130277):
//!
//! 1. Diagonal loop, by Chebyshev ring k = 1, 2, ...: a tile is reached (`v2`) when one of its 8 neighbours one ring in was
//!    reached and is clear (ring 1 always is). An opaque tile reached is marked but passes nothing on.
//! 2. Straight loop, by Manhattan distance m = 1, 2, ...: a tile is seen (`v`) when one of its 8 neighbours was seen at
//!    m - 1 (in practice the orthogonal neighbours one step in); a clear tile also needs `v2`, an opaque one does not.
//! 3. The eye's own tile is seen. Tiles that are not lit are then unseen (darkness).
//! 4. Opaque tiles still unseen are seen when both their east and west, or both their north and south neighbours are
//!    seen ("walls"); then, as a second pass over the result of the first, when a diagonal neighbour is seen and clear and
//!    the two tiles between are seen and opaque ("corners").
//!
//! Lit: the tile's area has luminosity; or a light reaches it (a turf or a movable directly on a turf, inside the box, with
//! luminosity L lights radius L - 1: everything closer than L - 1 and, on the ring L - 1, the tiles its own diagonal loop
//! reaches); or the eye is a mob with `see_in_dark` S (the same rule with L = S around the eye). A turf or obj eye has no
//! `see_in_dark`. Differences left (lights of luminosity > 1 next to walls) are in `runtime/conformance/sight_known_differences.md`.
//!
//! Lists come out by ring (the eye first), and inside a ring by x then y; each visible turf is followed by its area the first
//! time that area appears, then by its contents in contents order (a turf holds its objs before its mobs). `viewers()` and
//! `hearers()` list mobs scanning the box by x then y.
//!
//! Cost: the kernel allocates nothing per tile. Opacity and luminosity come from a per-cell cache ([`CellSight`]: opaque
//! things on the cell, the largest luminosity among the turf and its direct contents) kept current at its write points:
//! [`World::relocate`], a write of `opacity` or `luminosity` (`set_var`), [`World::replace_turf`]; `grow_z` invalidates it.
//! `BWORLD_SIGHT_CHECK=1` recounts every box cell from the objects on each call and reports a stale cache entry (`[sight]`).

use rustydream_bvm::{ObjId, Value};
use rustydream_image::StrId;

use crate::world::World;

/// What one map cell contributes to sight.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct CellSight {
    /// Opaque things on the cell (the turf counts as one).
    pub opaque: u16,
    /// The largest luminosity of the turf and its direct contents, capped at 255.
    pub lum: u8,
}

/// Which list a built-in wants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SightKind {
    View,
    OView,
    Viewers,
    OViewers,
    Hearers,
    OHearers,
    Range,
    ORange,
}

const ABSENT: i32 = i32::MIN;

/// A box of tiles around an eye, reused across calls.
#[derive(Default)]
pub struct Grid {
    /// World coordinates of the box's lower-left tile, and its level.
    x0: i32,
    y0: i32,
    z: i32,
    w: i32,
    h: i32,
    /// The eye, in box coordinates.
    ex: i32,
    ey: i32,
    /// Map cell index of each tile (`u32::MAX`: off the map).
    cell: Vec<u32>,
    opq: Vec<bool>,
    v: Vec<i32>,
    v2: Vec<i32>,
    lit: Vec<bool>,
    pend: Vec<bool>,
}

impl Grid {
    fn idx(&self, bx: i32, by: i32) -> Option<usize> {
        (bx >= 0 && by >= 0 && bx < self.w && by < self.h).then(|| (by * self.w + bx) as usize)
    }

    fn present(&self, bx: i32, by: i32) -> Option<usize> {
        self.idx(bx, by).filter(|i| self.cell[*i] != u32::MAX)
    }

    fn seen(&self, bx: i32, by: i32) -> bool {
        self.present(bx, by)
            .is_some_and(|i| self.v[i] != 0 && self.v[i] != ABSENT)
    }

    fn any_neighbour(&self, bx: i32, by: i32, of: &[i32], want: i32) -> bool {
        for dy in -1..=1 {
            for dx in -1..=1 {
                if (dx != 0 || dy != 0)
                    && self
                        .present(bx + dx, by + dy)
                        .is_some_and(|i| of[i] == want)
                {
                    return true;
                }
            }
        }
        false
    }

    /// The diagonal loop over rings 1..=max ring (fills `v2`).
    fn ring_loop(&mut self) {
        let max_ring = self
            .ex
            .max(self.w - 1 - self.ex)
            .max(self.ey)
            .max(self.h - 1 - self.ey);
        for k in 0..max_ring {
            let r = k + 1;
            for dx in -r..=r {
                let edge = dx.abs() == r;
                let mut dy = -r;
                while dy <= r {
                    let (bx, by) = (self.ex + dx, self.ey + dy);
                    if let Some(i) = self.present(bx, by) {
                        if self.any_neighbour(bx, by, &self.v2, k) {
                            self.v2[i] = if self.opq[i] { -1 } else { r };
                        }
                    }
                    dy = if edge || dy == r { dy + 1 } else { r };
                }
            }
        }
    }
}

/// The eye's properties that the kernel reads.
#[derive(Clone, Copy, Debug)]
struct Eye {
    /// `see_in_dark` (a mob's; 0 for any other eye).
    see_in_dark: i32,
    /// `see_invisible` (a mob's; anything else sees every invisibility).
    see_invisible: f32,
    /// The eye mob itself, when the centre is a mob.
    mob: Option<ObjId>,
    /// `sight & SEE_SELF`.
    see_self: bool,
    /// `sight & BLIND`.
    blind: bool,
}

const BLIND: i32 = 1;
const SEE_SELF: i32 = 32;

/// The box half-sizes `(left, right, down, up)` a distance argument asks for; `None` is an empty result.
fn box_of(dist: &Value, world_view: &Value) -> Option<(i32, i32, i32, i32)> {
    let text = |t: &[u8]| -> Option<(i32, i32, i32, i32)> {
        let s = String::from_utf8_lossy(t);
        if let Some((w, h)) = s.split_once('x') {
            let (w, h): (i32, i32) = (w.trim().parse().ok()?, h.trim().parse().ok()?);
            if w <= 0 || h <= 0 {
                return None;
            }
            // view("WxH"): an even side gives the extra tile to the left and below (sight corpus `shape_text`).
            Some((w / 2, (w - 1) / 2, h / 2, (h - 1) / 2))
        } else {
            let r: f32 = s.trim().parse().ok()?;
            (r >= 0.0).then(|| (r as i32, r as i32, r as i32, r as i32))
        }
    };
    match dist {
        // view(2.6) is view(2); a negative distance lists nothing (sight corpus `shape_odd_dist`).
        Value::Num(n) => (*n >= 0.0).then(|| {
            let r = n.min(10_000.0) as i32;
            (r, r, r, r)
        }),
        Value::Str(t) => text(t),
        // A missing distance is world.view.
        Value::Null => match world_view {
            Value::Num(n) if *n >= 0.0 => Some((*n as i32, *n as i32, *n as i32, *n as i32)),
            Value::Str(t) => text(t),
            _ => None,
        },
        _ => None,
    }
}

impl World {
    fn sight_num(&self, o: ObjId, id: StrId) -> f32 {
        let obj = self.obj(o);
        if let Some(ty) = obj.ty {
            if let Some(slot) = self.var_slot(ty, id) {
                return obj.slot(slot).and_then(Value::as_num).unwrap_or(0.0);
            }
        }
        obj.extra
            .iter()
            .find(|e| e.0 == id)
            .and_then(|e| e.1.as_num())
            .unwrap_or(0.0)
    }

    fn cell_index(&self, turf: ObjId) -> Option<usize> {
        let [x, y, z] = self.obj(turf).pos;
        if z == 0 {
            return None;
        }
        let [dx, dy, _] = self.dims;
        Some(
            usize::from(x - 1)
                + usize::from(y - 1) * usize::from(dx)
                + usize::from(z - 1) * usize::from(dx) * usize::from(dy),
        )
    }

    /// Count a cell from its objects.
    fn sight_count(&self, cell: usize) -> CellSight {
        let Some(Some(t)) = self.cells.get(cell).copied() else {
            return CellSight::default();
        };
        let b = self.names.builtin;
        let mut c = CellSight::default();
        let mut add = |o: ObjId| {
            if self.sight_num(o, b.opacity) != 0.0 {
                c.opaque += 1;
            }
            let l = self.sight_num(o, b.luminosity);
            if l > 0.0 {
                c.lum = c.lum.max(l.min(255.0) as u8);
            }
        };
        add(t);
        for &o in &self.obj(t).contents {
            add(o);
        }
        c
    }

    fn sight_cache_ready(&mut self) {
        if self.sight.valid && self.sight.cells.len() == self.cells.len() {
            return;
        }
        let n = self.cells.len();
        let mut cells = std::mem::take(&mut self.sight.cells);
        cells.clear();
        cells.extend((0..n).map(|i| self.sight_count(i)));
        self.sight.cells = cells;
        self.sight.valid = true;
        self.sight.rebuilds += 1;
    }

    /// A write point of the sight cache: the cell of `turf` is counted again (when the cache is built).
    pub(crate) fn sight_touch_turf(&mut self, turf: ObjId) {
        if !self.sight.valid {
            return;
        }
        if let Some(i) = self.cell_index(turf) {
            if i < self.sight.cells.len() && self.cells.get(i).copied().flatten() == Some(turf) {
                self.sight.cells[i] = self.sight_count(i);
                self.sight.recounts += 1;
            }
        }
    }

    /// A write point: `o`'s `opacity` or `luminosity` changed, or `o` moved off or onto `loc`.
    pub(crate) fn sight_touch(&mut self, o: ObjId) {
        if !self.sight.valid {
            return;
        }
        if self.obj(o).pos[2] != 0 {
            self.sight_touch_turf(o);
        } else if let Some(l) = self.obj(o).loc {
            if self.obj(l).pos[2] != 0 {
                self.sight_touch_turf(l);
            }
        }
    }

    /// Whether moving `o` can change a cell's sight entry (it is opaque or luminous).
    pub(crate) fn sight_relevant(&self, o: ObjId) -> bool {
        let b = self.names.builtin;
        self.sight.valid
            && (self.sight_num(o, b.opacity) != 0.0 || self.sight_num(o, b.luminosity) > 0.0)
    }

    /// `grow_z` and anything else that remakes cells: the cache is counted again on its next use.
    pub(crate) fn sight_invalidate(&mut self) {
        self.sight.valid = false;
    }

    fn area_lit(&self, turf: ObjId, memo: &mut Vec<(ObjId, bool)>) -> bool {
        let Some(a) = self.obj(turf).loc else {
            return false;
        };
        if let Some(m) = memo.iter().find(|m| m.0 == a) {
            return m.1;
        }
        let lit = self.sight_num(a, self.names.builtin.luminosity) > 0.0;
        memo.push((a, lit));
        lit
    }

    /// Fill `g` for an eye at `(x, y, z)` with the given box half-sizes; `light` applies darkness.
    fn visible_turfs(
        &mut self,
        g: &mut Grid,
        eye_at: [i32; 3],
        half: (i32, i32, i32, i32),
        eye: Eye,
        light: bool,
    ) {
        self.sight_cache_ready();
        let [dxm, dym, _] = self.dims.map(i32::from);
        let (l, r, d, u) = half;
        // Clip the box to the map: a box past the edge has no tiles there.
        let x0 = (eye_at[0] - l).max(1);
        let x1 = (eye_at[0] + r).min(dxm);
        let y0 = (eye_at[1] - d).max(1);
        let y1 = (eye_at[1] + u).min(dym);
        g.x0 = x0;
        g.y0 = y0;
        g.z = eye_at[2];
        g.w = (x1 - x0 + 1).max(1);
        g.h = (y1 - y0 + 1).max(1);
        g.ex = eye_at[0] - x0;
        g.ey = eye_at[1] - y0;
        let n = (g.w * g.h) as usize;
        for v in [&mut g.v, &mut g.v2] {
            v.clear();
            v.resize(n, 0);
        }
        g.cell.clear();
        g.cell.resize(n, u32::MAX);
        g.opq.clear();
        g.opq.resize(n, false);
        g.lit.clear();
        g.lit.resize(n, !light);
        g.pend.clear();
        g.pend.resize(n, false);
        let check = std::env::var_os("BWORLD_SIGHT_CHECK").is_some();
        let layer = (dxm * dym) as usize;
        for by in 0..g.h {
            for bx in 0..g.w {
                let i = (by * g.w + bx) as usize;
                let cell = (x0 + bx - 1) as usize
                    + (y0 + by - 1) as usize * dxm as usize
                    + (g.z - 1) as usize * layer;
                if self.cells.get(cell).copied().flatten().is_none() {
                    g.v[i] = ABSENT;
                    g.v2[i] = ABSENT;
                    continue;
                }
                g.cell[i] = cell as u32;
                let cs = self.sight.cells[cell];
                if check {
                    let fresh = self.sight_count(cell);
                    if fresh != cs {
                        eprintln!(
                            "[sight] stale cache at ({}, {}, {}): cached {cs:?}, counted {fresh:?}",
                            x0 + bx,
                            y0 + by,
                            g.z
                        );
                        self.sight.cells[cell] = fresh;
                    }
                }
                g.opq[i] = self.sight.cells[cell].opaque > 0;
            }
        }
        // 1. The diagonal loop.
        g.ring_loop();
        // 2. The straight loop.
        let max_sum = g.ex.max(g.w - 1 - g.ex) + g.ey.max(g.h - 1 - g.ey);
        for k in 0..max_sum {
            let m = k + 1;
            for dx in -m..=m {
                let dy = m - dx.abs();
                for sy in [dy, -dy] {
                    let (bx, by) = (g.ex + dx, g.ey + sy);
                    if let Some(i) = g.present(bx, by) {
                        if g.any_neighbour(bx, by, &g.v, k) {
                            if g.opq[i] {
                                g.v[i] = -1;
                            } else if g.v2[i] != 0 {
                                g.v[i] = m;
                            }
                        }
                    }
                    if dy == 0 {
                        break;
                    }
                }
            }
        }
        // 3. The eye, then darkness.
        let eye_i = (g.ey * g.w + g.ex) as usize;
        g.v[eye_i] = 1;
        if light {
            self.sight_light(g, eye);
            for i in 0..n {
                if g.cell[i] != u32::MAX && !g.lit[i] {
                    g.v[i] = 0;
                }
            }
        }
        // 4. Walls, then corners (each pass reads the result before it).
        for by in 0..g.h {
            for bx in 0..g.w {
                let i = (by * g.w + bx) as usize;
                if g.cell[i] == u32::MAX || !g.opq[i] || g.v[i] != 0 {
                    continue;
                }
                let ew = g.present(bx - 1, by).is_some()
                    && g.present(bx + 1, by).is_some()
                    && g.seen(bx - 1, by)
                    && g.seen(bx + 1, by);
                let ns = g.present(bx, by - 1).is_some()
                    && g.present(bx, by + 1).is_some()
                    && g.seen(bx, by - 1)
                    && g.seen(bx, by + 1);
                g.pend[i] = ew || ns;
            }
        }
        for i in 0..n {
            if g.pend[i] {
                g.v[i] = -1;
                g.pend[i] = false;
            }
        }
        for by in 0..g.h {
            for bx in 0..g.w {
                let i = (by * g.w + bx) as usize;
                if g.cell[i] == u32::MAX || !g.opq[i] || g.v[i] != 0 {
                    continue;
                }
                for (dx, dy) in [(1, 1), (1, -1), (-1, -1), (-1, 1)] {
                    let (Some(dg), Some(c1), Some(c2)) = (
                        g.present(bx + dx, by + dy),
                        g.present(bx, by + dy),
                        g.present(bx + dx, by),
                    ) else {
                        continue;
                    };
                    let on = |j: usize| g.v[j] != 0;
                    if on(dg) && on(c1) && on(c2) && !g.opq[dg] && g.opq[c1] && g.opq[c2] {
                        g.pend[i] = true;
                        break;
                    }
                }
            }
        }
        for i in 0..n {
            if g.pend[i] {
                g.v[i] = -1;
            }
        }
        self.sight.views += 1;
    }

    /// Mark `g.lit`: lit areas, the eye's see_in_dark, and the lights inside the box.
    fn sight_light(&mut self, g: &mut Grid, eye: Eye) {
        let n = g.lit.len();
        let mut memo: Vec<(ObjId, bool)> = Vec::new();
        let mut all_lit = true;
        for i in 0..n {
            if g.cell[i] == u32::MAX {
                continue;
            }
            let t = self.cells[g.cell[i] as usize].expect("present");
            g.lit[i] = self.area_lit(t, &mut memo);
            all_lit &= g.lit[i];
        }
        if all_lit {
            return;
        }
        // The eye's see_in_dark: light of that luminosity at the eye, through the eye's own diagonal loop.
        if eye.see_in_dark > 0 {
            let r = eye.see_in_dark - 1;
            for by in 0..g.h {
                for bx in 0..g.w {
                    let i = (by * g.w + bx) as usize;
                    if g.cell[i] == u32::MAX {
                        continue;
                    }
                    let ring = (bx - g.ex).abs().max((by - g.ey).abs());
                    if ring < r || (ring == r && g.v2[i] != 0) || ring == 0 {
                        g.lit[i] = true;
                    }
                }
            }
        }
        // Lights: a turf or a movable directly on a turf, inside the box.
        let mut lg = std::mem::take(&mut self.sight.light);
        for by in 0..g.h {
            for bx in 0..g.w {
                let i = (by * g.w + bx) as usize;
                if g.cell[i] == u32::MAX {
                    continue;
                }
                let lum = i32::from(self.sight.cells[g.cell[i] as usize].lum);
                if lum == 0 {
                    continue;
                }
                let r = lum - 1;
                if r == 0 {
                    g.lit[i] = true;
                    continue;
                }
                self.sight_light_reach(&mut lg, [g.x0 + bx, g.y0 + by, g.z], r);
                for ly in 0..lg.h {
                    for lx in 0..lg.w {
                        let j = (ly * lg.w + lx) as usize;
                        if lg.cell[j] == u32::MAX {
                            continue;
                        }
                        let ring = (lx - lg.ex).abs().max((ly - lg.ey).abs());
                        if ring < r || lg.v2[j] != 0 {
                            let (wx, wy) = (lg.x0 + lx, lg.y0 + ly);
                            if let Some(k) = g.present(wx - g.x0, wy - g.y0) {
                                g.lit[k] = true;
                            }
                        }
                    }
                }
            }
        }
        self.sight.light = lg;
    }

    /// The diagonal loop of a light at `at` with radius `r` (fills `lg.v2`).
    fn sight_light_reach(&self, lg: &mut Grid, at: [i32; 3], r: i32) {
        let [dxm, dym, _] = self.dims.map(i32::from);
        let x0 = (at[0] - r).max(1);
        let x1 = (at[0] + r).min(dxm);
        let y0 = (at[1] - r).max(1);
        let y1 = (at[1] + r).min(dym);
        lg.x0 = x0;
        lg.y0 = y0;
        lg.z = at[2];
        lg.w = x1 - x0 + 1;
        lg.h = y1 - y0 + 1;
        lg.ex = at[0] - x0;
        lg.ey = at[1] - y0;
        let n = (lg.w * lg.h) as usize;
        lg.v2.clear();
        lg.v2.resize(n, 0);
        lg.cell.clear();
        lg.cell.resize(n, u32::MAX);
        lg.opq.clear();
        lg.opq.resize(n, false);
        let layer = (dxm * dym) as usize;
        for by in 0..lg.h {
            for bx in 0..lg.w {
                let i = (by * lg.w + bx) as usize;
                let cell = (x0 + bx - 1) as usize
                    + (y0 + by - 1) as usize * dxm as usize
                    + (lg.z - 1) as usize * layer;
                if self.cells.get(cell).copied().flatten().is_none() {
                    lg.v2[i] = ABSENT;
                    continue;
                }
                lg.cell[i] = cell as u32;
                lg.opq[i] = self.sight.cells[cell].opaque > 0;
            }
        }
        lg.ring_loop();
    }

    fn eye_of(&self, center: ObjId) -> Eye {
        let b = self.names.builtin;
        if self.is_type(center, self.roots.mob) {
            let sight = self.sight_num(center, b.sight) as i32;
            Eye {
                see_in_dark: self.sight_num(center, b.see_in_dark) as i32,
                see_invisible: self.sight_num(center, b.see_invisible),
                mob: Some(center),
                see_self: sight & SEE_SELF != 0,
                blind: sight & BLIND != 0,
            }
        } else {
            Eye {
                see_in_dark: 0,
                see_invisible: f32::INFINITY,
                mob: None,
                see_self: false,
                blind: false,
            }
        }
    }

    /// The list a sight built-in returns. `args` are `[dist, center]` in either order. `view()` and `range()` of a movable also
    /// hold what it carries directly (not what a carried bag holds); `oview()`/`orange()` do not (host corpus
    /// `view_includes_carried`; tgui's `src_object in view(src)` for an item in the user's hand).
    pub fn sight_list(&mut self, kind: SightKind, args: &[Value]) -> Vec<Value> {
        let mut out = self.sight_list_inner(kind, args);
        if matches!(kind, SightKind::View | SightKind::Range) {
            let center = args.iter().find_map(|a| match a {
                Value::Obj(o) => Some(*o),
                _ => None,
            });
            if let Some(c) = center.filter(|c| self.objects.get(c.0 as usize).is_some_and(|o| !o.deleted && o.pos[2] == 0)) {
                if self.is_type(c, self.roots.movable) {
                    out.extend(self.obj(c).contents.iter().map(|o| Value::Obj(*o)));
                }
            }
        }
        out
    }

    fn sight_list_inner(&mut self, kind: SightKind, args: &[Value]) -> Vec<Value> {
        let (mut dist, mut center) = (
            args.first().cloned().unwrap_or(Value::Null),
            args.get(1).cloned().unwrap_or(Value::Null),
        );
        if matches!(dist, Value::Obj(_)) && !matches!(center, Value::Obj(_)) {
            std::mem::swap(&mut dist, &mut center);
        }
        let Value::Obj(c) = center else {
            // view() with no centre is view(usr): the host has no usr here.
            self.gap("sight: view()/viewers()/hearers() without a centre (usr) lists nothing");
            return Vec::new();
        };
        if self.objects.get(c.0 as usize).is_none_or(|o| o.deleted) {
            return Vec::new();
        }
        let world_view = self.world_view_value();
        let Some(half) = box_of(&dist, &world_view) else {
            return Vec::new();
        };
        let excl = matches!(
            kind,
            SightKind::OView | SightKind::OViewers | SightKind::OHearers | SightKind::ORange
        );
        let is_turf = self.obj(c).pos[2] != 0;
        let range = matches!(kind, SightKind::Range | SightKind::ORange);
        let eye = self.eye_of(c);
        // A centre that is not on a turf (inside an obj): its container and the container's contents.
        if !is_turf && !range {
            let loc = self.obj(c).loc;
            if let Some(l) = loc.filter(|l| self.obj(*l).pos[2] == 0) {
                if !matches!(kind, SightKind::View | SightKind::OView) {
                    return Vec::new();
                }
                if eye.blind {
                    return Vec::new();
                }
                let mut out = vec![Value::Obj(l)];
                out.extend(
                    self.obj(l)
                        .contents
                        .iter()
                        .filter(|o| !(excl && **o == c))
                        .map(|o| Value::Obj(*o)),
                );
                return out;
            }
        }
        let eye_turf = if is_turf {
            Some(c)
        } else {
            self.obj(c).loc.filter(|l| self.obj(*l).pos[2] != 0)
        };
        let Some(et) = eye_turf else {
            if range {
                // range() of something inside a container: the box around its outermost turf.
                if let Some(p) = self.coords(c) {
                    if let Some(t) = self.turf_at(i32::from(p[0]), i32::from(p[1]), i32::from(p[2]))
                    {
                        return self.sight_range_list(t, half, if excl { Some(c) } else { None });
                    }
                }
            }
            return Vec::new();
        };
        if range {
            return self.sight_range_list(et, half, if excl { Some(c) } else { None });
        }
        let p = self.obj(et).pos.map(i32::from);
        let mut g = std::mem::take(&mut self.sight.grid);
        let out = match kind {
            SightKind::View | SightKind::OView => {
                if eye.blind {
                    Vec::new()
                } else {
                    self.visible_turfs(&mut g, p, half, eye, true);
                    self.sight_view_list(&g, eye, c, is_turf, excl)
                }
            }
            SightKind::Hearers | SightKind::OHearers | SightKind::Viewers | SightKind::OViewers => {
                // Who is in earshot: the centre's view with no darkness, mobs only, by x then y.
                self.visible_turfs(&mut g, p, half, eye, false);
                let mut mobs = Vec::new();
                for bx in 0..g.w {
                    for by in 0..g.h {
                        if !g.seen(bx, by) {
                            continue;
                        }
                        let t =
                            self.cells[g.cell[(by * g.w + bx) as usize] as usize].expect("present");
                        for &o in &self.obj(t).contents {
                            if self.is_type(o, self.roots.mob) && !(excl && o == c) {
                                mobs.push(o);
                            }
                        }
                    }
                }
                if matches!(kind, SightKind::Viewers | SightKind::OViewers) {
                    // Of those, the ones that see the centre: through their own eyes, with their darkness and invisibility.
                    let c_invis = self.sight_num(c, self.names.builtin.invisibility);
                    let target = self.obj(et).pos.map(i32::from);
                    mobs.retain(|&m| {
                        let me = self.eye_of(m);
                        if me.blind || c_invis > me.see_invisible {
                            return false;
                        }
                        let Some(mt) = self.obj(m).loc.filter(|l| self.obj(*l).pos[2] != 0) else {
                            return false;
                        };
                        let mp = self.obj(mt).pos.map(i32::from);
                        self.visible_turfs(&mut g, mp, half, me, true);
                        g.present(target[0] - g.x0, target[1] - g.y0)
                            .is_some_and(|i| g.v[i] != 0)
                    });
                }
                mobs.into_iter().map(Value::Obj).collect()
            }
            SightKind::Range | SightKind::ORange => unreachable!("handled above"),
        };
        self.sight.grid = g;
        out
    }

    fn world_view_value(&mut self) -> Value {
        let id = self.names.intern(b"view");
        let name = rustydream_bvm::Name { id, text: b"view" };
        <World as rustydream_bvm::Host>::get_var(self, crate::world::WORLD_OBJ, name)
            .unwrap_or(Value::Null)
    }

    /// view()/oview(): visible turfs by ring, then x, then y; each followed by its area (first time) and its contents.
    fn sight_view_list(
        &self,
        g: &Grid,
        eye: Eye,
        center: ObjId,
        center_is_turf: bool,
        excl: bool,
    ) -> Vec<Value> {
        let invis = self.names.builtin.invisibility;
        let mut out = Vec::new();
        let mut areas: Vec<ObjId> = Vec::new();
        let max_ring = g.ex.max(g.w - 1 - g.ex).max(g.ey).max(g.h - 1 - g.ey);
        for r in 0..=max_ring {
            for dx in -r..=r {
                let edge = dx.abs() == r;
                let mut dy = -r;
                while dy <= r {
                    let (bx, by) = (g.ex + dx, g.ey + dy);
                    if let Some(i) = g.present(bx, by) {
                        if g.v[i] != 0 {
                            let t = self.cells[g.cell[i] as usize].expect("present");
                            let skip_turf = excl && center_is_turf && t == center;
                            if !skip_turf && self.sight_num(t, invis) <= eye.see_invisible {
                                out.push(Value::Obj(t));
                                if let Some(a) = self.obj(t).loc {
                                    if !areas.contains(&a) {
                                        areas.push(a);
                                        out.push(Value::Obj(a));
                                    }
                                }
                            }
                            if !skip_turf {
                                for &o in &self.obj(t).contents {
                                    if excl && o == center {
                                        continue;
                                    }
                                    let inv = self.sight_num(o, invis);
                                    let shown = if Some(o) == eye.mob {
                                        inv <= eye.see_invisible || eye.see_self
                                    } else {
                                        inv <= eye.see_invisible
                                    };
                                    if shown {
                                        out.push(Value::Obj(o));
                                    }
                                }
                            }
                        }
                    }
                    dy = if edge || dy == r { dy + 1 } else { r };
                }
            }
        }
        out
    }

    /// range()/orange(): every turf of the box in view() order, with areas and contents.
    fn sight_range_list(
        &mut self,
        eye_turf: ObjId,
        half: (i32, i32, i32, i32),
        excl: Option<ObjId>,
    ) -> Vec<Value> {
        let p = self.obj(eye_turf).pos.map(i32::from);
        let [dxm, dym, _] = self.dims.map(i32::from);
        let (l, r, d, u) = half;
        let max_ring = l.max(r).max(d).max(u).min(dxm.max(dym));
        let mut out = Vec::new();
        let mut areas: Vec<ObjId> = Vec::new();
        for ring in 0..=max_ring {
            for dx in -ring..=ring {
                let edge = dx.abs() == ring;
                let mut dy = -ring;
                while dy <= ring {
                    if dx >= -l && dx <= r && dy >= -d && dy <= u {
                        if let Some(t) = self.turf_at(p[0] + dx, p[1] + dy, p[2]) {
                            let skip_turf = excl == Some(t);
                            if !skip_turf {
                                out.push(Value::Obj(t));
                                if let Some(a) = self.obj(t).loc {
                                    if !areas.contains(&a) {
                                        areas.push(a);
                                        out.push(Value::Obj(a));
                                    }
                                }
                                out.extend(
                                    self.obj(t)
                                        .contents
                                        .iter()
                                        .filter(|o| excl != Some(**o))
                                        .map(|o| Value::Obj(*o)),
                                );
                            }
                        }
                    }
                    dy = if edge || dy == ring { dy + 1 } else { ring };
                }
            }
        }
        out
    }
}

/// The world's sight state: the per-cell cache, the reusable grids and counters.
#[derive(Default)]
pub struct SightCache {
    pub cells: Vec<CellSight>,
    pub valid: bool,
    grid: Grid,
    light: Grid,
    /// Kernel runs, full cache builds, single-cell recounts (printed with the boot report).
    pub views: u64,
    pub rebuilds: u64,
    pub recounts: u64,
}
