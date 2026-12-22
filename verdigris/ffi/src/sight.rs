//! Binds for the world opacity layer (the grid's [`BlockKind::Opacity`]
//! faces): DM writes each turf's `directional_opacity` here, and sight users
//! (lighting, line of sight) read [`vg_core::propagate::view::view`] over it. Coordinates are DM's
//! one-based turf coordinates.
use vg_host::prelude::*;
use eyre::{Result, bail, eyre};
use vg_core::grid::{BlockKind, Dir};
use vg_core::propagate::view::ViewScratch;

use crate::arg::num;
use crate::world::with_world;

thread_local! {
    // Capacity only. Each call reads the live layer, including changes since the previous query.
    pub(crate) static SIGHT: std::cell::RefCell<ViewScratch> = std::cell::RefCell::default();
}

/// Writes the opacity of changed turfs: `cells` is a flat list of
/// `x, y, z, mask` (`mask` is BYOND directions, `ALL_CARDINALS` for a fully
/// opaque turf). Returns how many cells were written; a cell outside the grid
/// (not configured yet, or a z-level it has not grown to) is skipped.
/// @dm-signature (cells: list(num)) -> num
#[auxmacros::bind("/proc/sight_set_cells")]
fn sight_set_cells(cells: HostValue) -> Result<HostValue> {
    let values = crate::arg::numbers(&cells)?;
    if values.len() % 4 != 0 {
        bail!(
            "sight_set_cells: {} values is not a list of x, y, z, mask",
            values.len()
        );
    }
    let written = with_world(|w| {
        let dims = w.grid().map_err(|e| eyre!("{e}"))?.dims();
        let mut written = 0u32;
        w.edit_grid(|g| {
            for c in values.chunks_exact(4) {
                let (x, y, z) = (c[0] as u32, c[1] as u32, c[2] as u32);
                if x == 0 || y == 0 || z == 0 {
                    continue;
                }
                if let Some(index) = dims.index(x - 1, y - 1, z - 1) {
                    g.set_blocked(BlockKind::Opacity, index, Dir(c[3] as u8 & 0b1111));
                    written += 1;
                }
            }
        })
        .map_err(|e| eyre!("{e}"))?;
        Ok(written)
    })?;
    Ok(HostValue::new_num(written as f32))
}

/// The turfs a viewer standing on `center` (a turf) sees within `range`
/// through the opacity layer, as a list of turfs on its z-level (the grid cell
/// index is BYOND's turf reference id, so no coordinates cross back), or past
/// a seam on the level it leads to. Empty off the grid.
/// @dm-signature (center: /turf, range: num) -> list
#[auxmacros::bind("/proc/sight_view")]
fn sight_view(center: HostValue, range: HostValue) -> Result<HostValue> {
    let cell = center.get_ref()?;
    let range = num(&range)?;
    if !(range >= 0.0) {
        bail!("sight_view: bad range {range}");
    }
    let cells = with_world(|w| {
        let grid = w.grid().map_err(|e| eyre!("{e}"))?;
        Ok(SIGHT.with_borrow_mut(|s| s.view(&grid, BlockKind::Opacity, cell, range as u32)))
    })?;
    let items: Vec<HostValue> = cells
        .into_iter()
        .map(|c| HostValue::new_ref(HostType::Turf, c))
        .collect();
    Ok(crate::held::hand_list(&items)?)
}

/// DM prints a whole number without a decimal point, as the key's text does.
fn margin_text(margin: &HostValue) -> Result<String> {
    let margin = num(margin)?;
    Ok(if margin.fract() == 0.0 {
        format!("{}", margin as i64)
    } else {
        format!("{margin}")
    })
}

/// What [`sight_view`] returns and the light's shape key in one walk: a list whose first entry is the key (`"margin|dx,dy,...|blocked dx,dy,..."`,
/// exactly what `shape_key` builds from the cells seen) and whose other entries are the turfs seen, the centre first. A light that is off the grid
/// gets an empty list. Beside a seam the turfs are the real cells past it and the key has a fourth section, each turf's window offset in order.
/// @dm-signature (center: /turf, range: num, margin: num) -> list
#[auxmacros::bind("/proc/sight_view_keyed")]
fn sight_view_keyed(center: HostValue, range: HostValue, margin: HostValue) -> Result<HostValue> {
    let cell = center.get_ref()?;
    let range = num(&range)?;
    if !(range >= 0.0) {
        bail!("sight_view_keyed: bad range {range}");
    }
    let margin = margin_text(&margin)?;
    let keyed = with_world(|w| {
        let grid = w.grid().map_err(|e| eyre!("{e}"))?;
        Ok(SIGHT.with_borrow_mut(|s| {
            s.keyed_view(&grid, BlockKind::Opacity, cell, range as u32, &margin, |_, _, _| {})
        }))
    })?;
    let Some((key, cells)) = keyed else {
        return Ok(crate::held::hand_list(&[])?);
    };
    let mut items: Vec<crate::held::Held> = Vec::with_capacity(cells.len() + 1);
    items.push(crate::held::Held::new_str(key)?);
    for c in cells {
        items.push(crate::held::Held::adopt(HostValue::new_ref(HostType::Turf, c)));
    }
    Ok(crate::held::hand_owned_list(items)?)
}

