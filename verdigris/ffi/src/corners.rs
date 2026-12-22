//! Binds for client lighting's corner layer (`vg_core::propagate::corners`, DM side `code/content/lighting/lighting_smoothing.dm`): the lights as
//! the floor model reads them, the turf samples, the redraw queue and the levels each tile was drawn at live here; DM queues the turfs to look
//! at and applies the underlays the redraws answer with. All of it runs on the game thread (DM calls in), so the layer is thread-local, and it
//! is made again whenever the world is (`world::reset`): a soft reboot starts with no light.
use std::cell::RefCell;

use vg_host::prelude::*;
use eyre::{Result, bail, eyre};
use vg_core::grid::{BlockKind, Grid};
use vg_core::propagate::corners::{CornerLayer, CornerLight, Redraw};

use crate::arg::num;
use crate::held::{Held, HeldRead};
use crate::sight::SIGHT;
use crate::world::with_world;

thread_local! {
    static LAYER: RefCell<CornerLayer> = RefCell::new(CornerLayer::new());
}

pub use vg_core::propagate::corners::{CornerCheckpoint, LegacyCornerCheckpoint, legacy_checkpoint};

pub fn lighting_checkpoint() -> CornerCheckpoint {
    LAYER.with_borrow(CornerLayer::checkpoint)
}

pub fn restore_lighting(data: CornerCheckpoint) -> Result<(), &'static str> {
    LAYER.set(CornerLayer::from_checkpoint(data)?);
    Ok(())
}

/// Forgets every light, sample, level and queued redraw (the world was made again).
pub fn reset() {
    LAYER.with_borrow_mut(|l| *l = CornerLayer::new());
    SIGHT.with_borrow_mut(|s| *s = Default::default());
}

/// Runs `f` on the layer with the opacity grid, the layer fitted to the grid's size first.
fn with_layer<T>(f: impl FnOnce(&mut CornerLayer, &Grid) -> Result<T>) -> Result<T> {
    with_world(|w| {
        let grid = w.grid().map_err(|e| eyre!("{e}"))?;
        LAYER.with_borrow_mut(|layer| {
            layer.fit(grid.dims());
            f(layer, &grid)
        })
    })
}

/// A light id: a whole number DM hands out.
fn light_id(v: &HostValue) -> Result<u32> {
    crate::arg::whole(v, "light id")
}

/// DM prints a whole number without a decimal point, as the key's text does.
fn margin_text(margin: f32) -> String {
    if margin.fract() == 0.0 {
        format!("{}", margin as i64)
    } else {
        format!("{margin}")
    }
}

/// `sight_view_keyed()` for a glowing light, and the light filed for the corner layer from the same walk: the list is the shape key and the
/// turfs seen (the centre first), exactly as `sight_view_keyed` returns it, and light `id` is put with that reach, its glow's half width in
/// pixels, drawn alpha (0..255) and tint (0..255 a channel). A light off the grid gets an empty list and is dropped. Beside a seam (a published
/// connection near, `vg_set_seam_links`) the turfs seen are the real cells past it, on their own levels, and the key carries their window
/// offsets as a fourth section (`propagate::view`); the light is filed by those cells.
#[allow(clippy::too_many_arguments)]
/// @dm-signature (id: num, center: /turf, range: num, margin: num, half_width: num, alpha: num, red: num, green: num, blue: num) -> list
#[auxmacros::bind("/proc/glow_corner_view")]
fn glow_corner_view(
    id: HostValue,
    center: HostValue,
    range: HostValue,
    margin: HostValue,
    half_width: HostValue,
    alpha: HostValue,
    red: HostValue,
    green: HostValue,
    blue: HostValue,
) -> Result<HostValue> {
    let id = light_id(&id)?;
    let cell = center.get_ref()?;
    let range = num(&range)?;
    if !(range >= 0.0) {
        bail!("glow_corner_view: bad range {range}");
    }
    let margin = margin_text(num(&margin)?);
    let (half_width, alpha) = (num(&half_width)?, num(&alpha)?);
    let tint = [num(&red)?, num(&green)?, num(&blue)?];
    let keyed = with_layer(|layer, grid| {
        let dims = grid.dims();
        let mut reach = Vec::new();
        let mut seam_cells = Vec::new();
        let (keyed, crossed) = SIGHT.with_borrow_mut(|s| {
            let keyed = s.keyed_view(grid, BlockKind::Opacity, cell, range as u32, &margin, |dx, dy, real| {
                reach.push((dx, dy));
                seam_cells.push(real);
            });
            (keyed, s.crossed_seam())
        });
        // Across a seam the light is filed by the real cell of each offset; with none near, by offsets on its own level as before.
        let seam = if crossed { seam_cells } else { Vec::new() };
        let Some((key, cells)) = keyed else {
            layer.drop_light(id);
            return Ok(None);
        };
        let Some((x, y, z)) = dims.coords(cell) else {
            layer.drop_light(id);
            return Ok(None);
        };
        layer.put_light(id, CornerLight { x, y, z, half_width, alpha, tint, reach, cells: seam });
        Ok(Some((key, cells)))
    })?;
    let Some((key, cells)) = keyed else {
        return Ok(crate::held::hand_list(&[])?);
    };
    let mut items: Vec<Held> = Vec::with_capacity(cells.len() + 1);
    items.push(Held::new_str(key)?);
    for c in cells {
        items.push(Held::adopt(HostValue::new_ref(HostType::Turf, c)));
    }
    Ok(crate::held::hand_owned_list(items)?)
}

/// Light `id` stopped glowing.
/// @dm-signature (id: num) -> null
#[auxmacros::bind("/proc/glow_corner_drop")]
fn glow_corner_drop(id: HostValue) -> Result<HostValue> {
    let id = light_id(&id)?;
    with_layer(|layer, _| {
        layer.drop_light(id);
        Ok(())
    })?;
    Ok(HostValue::null())
}

/// Samples the turfs of `rows`, a flat list of `turf, scale, sun red, sun green, sun blue` (scale -1: the turf has no sample, a blocker or outside
/// dynamic lighting; else its stair scale, 1 for a plain floor; the sun 0..1 a channel, `turf.sun_light()`). Returns `list(changed, dark joins)`.
/// @dm-signature (rows: list(/turf|num)) -> list
#[auxmacros::bind("/proc/glow_corner_sample")]
fn glow_corner_sample(rows: HostValue) -> Result<HostValue> {
    let values = rows.held_list()?;
    if values.len() % 5 != 0 {
        bail!("glow_corner_sample: {} values is not a list of turf, scale, sun red, sun green, sun blue", values.len());
    }
    let mut cells = Vec::with_capacity(values.len() / 5);
    for row in values.chunks_exact(5) {
        let scale = num(&row[1])?;
        let sun = [num(&row[2])?, num(&row[3])?, num(&row[4])?];
        cells.push((row[0].get_ref()?, (scale >= 0.0).then_some((scale, sun))));
    }
    let (changed, joined) = with_layer(|layer, grid| {
        let joined = layer.stats.dark_joined;
        let changed = cells.iter().filter(|(c, s)| layer.take_sample(grid, *c, *s)).count();
        Ok((changed, layer.stats.dark_joined - joined))
    })?;
    Ok(crate::held::hand_list(&[HostValue::new_num(changed as f32), HostValue::new_num(joined as f32)])?)
}

/// Queues the turfs of `turfs` for a redraw.
/// @dm-signature (turfs: list(/turf)) -> null
#[auxmacros::bind("/proc/glow_corner_queue")]
fn glow_corner_queue(turfs: HostValue) -> Result<HostValue> {
    let values = turfs.held_list()?;
    let cells: Vec<u32> = values.iter().map(|t| t.get_ref()).collect::<Result<_, _>>()?;
    with_layer(|layer, _| {
        for c in cells {
            layer.queue_redraw(c);
        }
        Ok(())
    })?;
    Ok(HostValue::null())
}

/// Redraws up to `max` queued tiles. Returns a flat list: the tiles taken off the queue, then a row of fifteen for each tile whose underlay
/// changes: the turf, 1 (it loses its underlay) or 2 (it takes one), the levels text ("" for 1), and the twelve corner channels (south-west,
/// south-east, north-west, north-east; red, green, blue each; 0 for 1).
/// @dm-signature (max: num) -> list
#[auxmacros::bind("/proc/glow_corner_draw")]
fn glow_corner_draw(max: HostValue) -> Result<HostValue> {
    let max = crate::arg::whole(&max, "max")? as usize;
    let (taken, rows) = with_layer(|layer, grid| Ok(layer.redraw_batch(grid, max)))?;
    let mut out = Vec::with_capacity(1 + rows.len() * 15);
    out.push(HostValue::new_num(taken as f32));
    // Each distinct string stays owned until hand_list takes its references.
    // Turf IDs and numeric channels are immediate values, so a second full
    // buffer of Held wrappers would only copy the same fifteen values per row.
    let mut strings = rustc_hash::FxHashMap::default();
    for (cell, redraw) in rows {
        let (op, levels, channels) = match redraw {
            Redraw::Undraw => (1.0, String::new(), [0.0; 12]),
            Redraw::Draw(levels, channels) => (2.0, levels, channels),
            Redraw::Kept => unreachable!("unchanged rows are filtered by redraw_batch"),
        };
        let text = match strings.entry(levels) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => {
                let value = Held::new_str(e.key().as_bytes())?;
                e.insert(value)
            }
        };
        out.push(HostValue::new_ref(HostType::Turf, cell));
        out.push(HostValue::new_num(op));
        out.push(text.raw());
        out.extend(channels.map(HostValue::new_num));
    }
    Ok(crate::held::hand_list(&out)?)
}

/// What the layer holds for `turf` (tests, debugging): `list(sample, levels, queued)`: the sample as `list(red, green, blue)` or null, the
/// levels text it was drawn at or null, 1 while it waits for a redraw.
/// @dm-signature (turf: /turf) -> list
#[auxmacros::bind("/proc/glow_corner_turf")]
fn glow_corner_turf(turf: HostValue) -> Result<HostValue> {
    let cell = turf.get_ref()?;
    let (sample, levels, queued) = with_layer(|layer, _| {
        Ok((layer.sample(cell), layer.levels(cell).map(str::to_owned), layer.redraw_queued(cell)))
    })?;
    let sample = match sample {
        Some(s) => {
            let values: Vec<HostValue> = s.iter().map(|v| HostValue::new_num(*v)).collect();
            Held::adopt(crate::held::hand_list(&values)?)
        }
        None => Held::adopt(HostValue::null()),
    };
    let levels = match levels {
        Some(l) => Held::new_str(l)?,
        None => Held::adopt(HostValue::null()),
    };
    Ok(crate::held::hand_owned_list(vec![sample, levels, Held::adopt(HostValue::new_num(if queued { 1.0 } else { 0.0 }))])?)
}

/// The corner of tile `turf` towards (`sx`, `sy`) (tests): `list(red, green, blue)`, or null when the tile has no sample.
/// @dm-signature (turf: /turf, sx: num, sy: num) -> list
#[auxmacros::bind("/proc/glow_corner_vertex")]
fn glow_corner_vertex(turf: HostValue, sx: HostValue, sy: HostValue) -> Result<HostValue> {
    let cell = turf.get_ref()?;
    let (sx, sy) = (crate::arg::signed(&sx, "sx")?, crate::arg::signed(&sy, "sy")?);
    let corner = with_layer(|layer, grid| Ok(layer.vertex(grid, cell, i64::from(sx), i64::from(sy))))?;
    match corner {
        Some(rgb) => {
            let values: Vec<HostValue> = rgb.iter().map(|v| HostValue::new_num(*v)).collect();
            Ok(crate::held::hand_list(&values)?)
        }
        None => Ok(HostValue::null()),
    }
}

/// The layer's state for DM's log line: `list(lights, redraws queued, samples taken, samples changed, dark joins, corner reads, redraws)`.
/// @dm-signature () -> list
#[auxmacros::bind("/proc/glow_corner_stats")]
fn glow_corner_stats() -> Result<HostValue> {
    let (lights, queued, s) = with_layer(|layer, _| Ok((layer.light_count(), layer.redraw_len(), layer.stats)))?;
    let values: Vec<HostValue> = [
        lights as f32,
        queued as f32,
        s.samples as f32,
        s.changed as f32,
        s.dark_joined as f32,
        s.corner_reads as f32,
        s.redraws as f32,
    ]
    .iter()
    .map(|v| HostValue::new_num(*v))
    .collect();
    Ok(crate::held::hand_list(&values)?)
}

/// Forgets every sample, level and queued redraw (client lighting off; the lights go with their glows).
/// @dm-signature () -> null
#[auxmacros::bind("/proc/glow_corner_clear")]
fn glow_corner_clear() -> Result<HostValue> {
    with_layer(|layer, _| {
        layer.clear();
        Ok(())
    })?;
    Ok(HostValue::null())
}
