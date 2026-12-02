//! Binds for client lighting's corner layer (`vg_core::propagate::corners`, DM side `code/content/lighting/lighting_smoothing.dm`): the lights as
//! the floor model reads them, the turf samples, the redraw queue and the levels each tile was drawn at live here; DM queues the turfs to look
//! at and applies the underlays the redraws answer with. All of it runs on the game thread (DM calls in), so the layer is thread-local, and it
//! is made again whenever the world is (`world::reset`): a soft reboot starts with no light.
use std::cell::RefCell;

use byondapi::prelude::*;
use eyre::{Result, bail, eyre};
use vg_core::grid::{BlockKind, Grid};
use vg_core::propagate::corners::{CornerLayer, CornerLight, Redraw};
use vg_core::propagate::view::keyed_view;

use crate::arg::num;
use crate::held::{Held, HeldRead};
use crate::world::with_world;

thread_local! {
    static LAYER: RefCell<CornerLayer> = RefCell::new(CornerLayer::new());
}

/// Forgets every light, sample, level and queued redraw (the world was made again).
pub fn reset() {
    LAYER.with_borrow_mut(|l| *l = CornerLayer::new());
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
fn light_id(v: &ByondValue) -> Result<u32> {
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
/// pixels, drawn alpha (0..255) and tint (0..255 a channel). A light off the grid gets an empty list and is dropped.
#[allow(clippy::too_many_arguments)]
#[auxmacros::bind("/proc/glow_corner_view")]
fn glow_corner_view(
    id: ByondValue,
    center: ByondValue,
    range: ByondValue,
    margin: ByondValue,
    half_width: ByondValue,
    alpha: ByondValue,
    red: ByondValue,
    green: ByondValue,
    blue: ByondValue,
) -> Result<ByondValue> {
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
        let Some((key, cells)) = keyed_view(grid, BlockKind::Opacity, cell, range as u32, &margin) else {
            layer.drop_light(id);
            return Ok(None);
        };
        let Some((x, y, z)) = dims.coords(cell) else {
            layer.drop_light(id);
            return Ok(None);
        };
        let reach = cells
            .iter()
            .filter_map(|c| dims.coords(*c))
            .map(|(cx, cy, _)| ((i64::from(cx) - i64::from(x)) as i32, (i64::from(cy) - i64::from(y)) as i32))
            .collect();
        layer.put_light(id, CornerLight { x, y, z, half_width, alpha, tint, reach });
        Ok(Some((key, cells)))
    })?;
    let Some((key, cells)) = keyed else {
        return Ok(crate::held::hand_list(&[])?);
    };
    let mut items: Vec<Held> = Vec::with_capacity(cells.len() + 1);
    items.push(Held::new_str(key)?);
    for c in cells {
        items.push(Held::adopt(ByondValue::new_ref(ValueType::Turf, c)));
    }
    Ok(crate::held::hand_owned_list(items)?)
}

/// Light `id` stopped glowing.
#[auxmacros::bind("/proc/glow_corner_drop")]
fn glow_corner_drop(id: ByondValue) -> Result<ByondValue> {
    let id = light_id(&id)?;
    with_layer(|layer, _| {
        layer.drop_light(id);
        Ok(())
    })?;
    Ok(ByondValue::null())
}

/// Samples the turfs of `pairs`, a flat list of `turf, scale` (scale -1: the turf has no sample, a blocker or outside dynamic lighting; else
/// its stair scale, 1 for a plain floor). Returns `list(changed, dark joins)`.
#[auxmacros::bind("/proc/glow_corner_sample")]
fn glow_corner_sample(pairs: ByondValue) -> Result<ByondValue> {
    let values = pairs.held_list()?;
    if values.len() % 2 != 0 {
        bail!("glow_corner_sample: {} values is not a list of turf, scale", values.len());
    }
    let mut cells = Vec::with_capacity(values.len() / 2);
    for pair in values.chunks_exact(2) {
        let scale = num(&pair[1])?;
        cells.push((pair[0].get_ref()?, (scale >= 0.0).then_some(scale)));
    }
    let (changed, joined) = with_layer(|layer, _| {
        let joined = layer.stats.dark_joined;
        let changed = cells.iter().filter(|(c, s)| layer.take_sample(*c, *s)).count();
        Ok((changed, layer.stats.dark_joined - joined))
    })?;
    Ok(crate::held::hand_list(&[ByondValue::new_num(changed as f32), ByondValue::new_num(joined as f32)])?)
}

/// Queues the turfs of `turfs` for a redraw.
#[auxmacros::bind("/proc/glow_corner_queue")]
fn glow_corner_queue(turfs: ByondValue) -> Result<ByondValue> {
    let values = turfs.held_list()?;
    let cells: Vec<u32> = values.iter().map(|t| t.get_ref()).collect::<Result<_, _>>()?;
    with_layer(|layer, _| {
        for c in cells {
            layer.queue_redraw(c);
        }
        Ok(())
    })?;
    Ok(ByondValue::null())
}

/// Redraws up to `max` queued tiles. Returns a flat list: the tiles taken off the queue, then a row of fifteen for each tile whose underlay
/// changes: the turf, 1 (it loses its underlay) or 2 (it takes one), the levels text ("" for 1), and the twelve corner channels (south-west,
/// south-east, north-west, north-east; red, green, blue each; 0 for 1).
#[auxmacros::bind("/proc/glow_corner_draw")]
fn glow_corner_draw(max: ByondValue) -> Result<ByondValue> {
    let max = crate::arg::whole(&max, "max")? as usize;
    let (taken, rows) = with_layer(|layer, grid| {
        let mut rows = Vec::new();
        let mut taken = 0usize;
        while taken < max {
            let Some(cell) = layer.next_redraw() else {
                break;
            };
            taken += 1;
            match layer.redraw_tile(grid, cell) {
                Redraw::Kept => {}
                Redraw::Undraw => rows.push((cell, None)),
                Redraw::Draw(levels, m) => rows.push((cell, Some((levels, m)))),
            }
        }
        Ok((taken, rows))
    })?;
    let mut out: Vec<Held> = Vec::with_capacity(1 + rows.len() * 15);
    out.push(Held::adopt(ByondValue::new_num(taken as f32)));
    for (cell, drawn) in rows {
        out.push(Held::adopt(ByondValue::new_ref(ValueType::Turf, cell)));
        match drawn {
            None => {
                out.push(Held::adopt(ByondValue::new_num(1.0)));
                out.push(Held::new_str("")?);
                for _ in 0..12 {
                    out.push(Held::adopt(ByondValue::new_num(0.0)));
                }
            }
            Some((levels, m)) => {
                out.push(Held::adopt(ByondValue::new_num(2.0)));
                out.push(Held::new_str(levels)?);
                for v in m {
                    out.push(Held::adopt(ByondValue::new_num(v)));
                }
            }
        }
    }
    Ok(crate::held::hand_owned_list(out)?)
}

/// What the layer holds for `turf` (tests, debugging): `list(sample, levels, queued)`: the sample as `list(red, green, blue)` or null, the
/// levels text it was drawn at or null, 1 while it waits for a redraw.
#[auxmacros::bind("/proc/glow_corner_turf")]
fn glow_corner_turf(turf: ByondValue) -> Result<ByondValue> {
    let cell = turf.get_ref()?;
    let (sample, levels, queued) = with_layer(|layer, _| {
        Ok((layer.sample(cell), layer.levels(cell).map(str::to_owned), layer.redraw_queued(cell)))
    })?;
    let sample = match sample {
        Some(s) => {
            let values: Vec<ByondValue> = s.iter().map(|v| ByondValue::new_num(*v)).collect();
            Held::adopt(crate::held::hand_list(&values)?)
        }
        None => Held::adopt(ByondValue::null()),
    };
    let levels = match levels {
        Some(l) => Held::new_str(l)?,
        None => Held::adopt(ByondValue::null()),
    };
    Ok(crate::held::hand_owned_list(vec![sample, levels, Held::adopt(ByondValue::new_num(if queued { 1.0 } else { 0.0 }))])?)
}

/// The light the floor of `turf` would be sampled at with stair `scale` (tests: the same number `client_flat_light_rgb(T, TRUE)` works out),
/// as `list(red, green, blue)`.
#[auxmacros::bind("/proc/glow_corner_light_at")]
fn glow_corner_light_at(turf: ByondValue, scale: ByondValue) -> Result<ByondValue> {
    let cell = turf.get_ref()?;
    let scale = num(&scale)?;
    let rgb = with_layer(|layer, _| Ok(layer.light_at(cell, scale)))?;
    let values: Vec<ByondValue> = rgb.iter().map(|v| ByondValue::new_num(*v)).collect();
    Ok(crate::held::hand_list(&values)?)
}

/// The corner of tile `turf` towards (`sx`, `sy`) (tests): `list(red, green, blue)`, or null when the tile has no sample.
#[auxmacros::bind("/proc/glow_corner_vertex")]
fn glow_corner_vertex(turf: ByondValue, sx: ByondValue, sy: ByondValue) -> Result<ByondValue> {
    let cell = turf.get_ref()?;
    let (sx, sy) = (crate::arg::signed(&sx, "sx")?, crate::arg::signed(&sy, "sy")?);
    let corner = with_layer(|layer, grid| Ok(layer.vertex(grid, cell, i64::from(sx), i64::from(sy))))?;
    match corner {
        Some(rgb) => {
            let values: Vec<ByondValue> = rgb.iter().map(|v| ByondValue::new_num(*v)).collect();
            Ok(crate::held::hand_list(&values)?)
        }
        None => Ok(ByondValue::null()),
    }
}

/// The layer's state for DM's log line: `list(lights, redraws queued, samples taken, samples changed, dark joins, corner reads, redraws)`.
#[auxmacros::bind("/proc/glow_corner_stats")]
fn glow_corner_stats() -> Result<ByondValue> {
    let (lights, queued, s) = with_layer(|layer, _| Ok((layer.light_count(), layer.redraw_len(), layer.stats)))?;
    let values: Vec<ByondValue> = [
        lights as f32,
        queued as f32,
        s.samples as f32,
        s.changed as f32,
        s.dark_joined as f32,
        s.corner_reads as f32,
        s.redraws as f32,
    ]
    .iter()
    .map(|v| ByondValue::new_num(*v))
    .collect();
    Ok(crate::held::hand_list(&values)?)
}

/// Forgets every sample, level and queued redraw (client lighting off; the lights go with their glows).
#[auxmacros::bind("/proc/glow_corner_clear")]
fn glow_corner_clear() -> Result<ByondValue> {
    with_layer(|layer, _| {
        layer.clear();
        Ok(())
    })?;
    Ok(ByondValue::null())
}
