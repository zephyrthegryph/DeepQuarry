//! Binds for the propagation users (`simulation.md` §8): radiation shielding
//! and EMP falloff, each through a seam window beside a published connection
//! (`vg_core::propagate::window`).
//!
//! The radiation insulation layer is a main-owned global of the world
//! ([`RadiationLayer`]), not a process static; every call is synchronous.
//! Coordinates are DM's one-based turf coordinates.
use eyre::{Result, bail, eyre};
use vg_core::grid::GridDims;
use vg_core::propagate::radiation::RAYS_PER_CHUNK;
use vg_core::propagate::{RadiationField, SeamWindow, emp};
use vg_host::prelude::*;

use crate::world::with_world;

/// The radiation transmission field, sized on the first
/// `radiation_set_cells` (registered in `world::register`).
#[derive(Default)]
#[cfg_attr(feature = "inproc", derive(serde::Serialize, serde::Deserialize))]
pub struct RadiationLayer(pub Option<RadiationField>);

use crate::arg::{num, number_list, numbers, whole};

/// One-based DM coordinate to zero-based.
fn coord(value: &HostValue) -> Result<u32> {
    let n = num(value)?;
    if !n.is_finite() || n < 1.0 {
        bail!("invalid turf coordinate {n}");
    }
    Ok(n as u32 - 1)
}

/// Writes radiation transmission for changed turfs. `cells` is a flat list of
/// `x, y, z, transmission`. The field is sized to the plane `max_x` by
/// `max_y` (z-levels are added as written) and reset if the plane changes.
/// @dm-signature (max_x: num, max_y: num, cells: list(num)) -> null
#[auxmacros::bind("/proc/radiation_set_cells")]
fn radiation_set_cells(max_x: HostValue, max_y: HostValue, cells: HostValue) -> Result<HostValue> {
    let Some(dims) = GridDims::planar(whole(&max_x, "max_x")?, whole(&max_y, "max_y")?) else {
        bail!("invalid radiation grid plane");
    };
    let values = numbers(&cells)?;
    trace_stats().cells.add((values.len() / 4) as u64);
    with_world(|w| {
        let layer = w.global_mut::<RadiationLayer>().map_err(|e| eyre!("{e}"))?;
        let field = match layer.0.as_mut() {
            Some(field) if field.dims() == dims => field,
            _ => layer.0.insert(RadiationField::new(dims)),
        };
        for cell in values.chunks_exact(4) {
            let (x, y, z) = (cell[0] as u32, cell[1] as u32, cell[2] as u32);
            if x == 0 || y == 0 || z == 0 {
                continue;
            }
            if let Some(index) = dims.index(x - 1, y - 1, z - 1) {
                field.set_transmission(index, cell[3]);
            }
        }
        Ok(())
    })?;
    Ok(HostValue::null())
}

/// Read once. Only large pulses opt into the idle frame pool. In shadow
/// mode the old scalar path supplies the live answer even on disagreement.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BatchMode {
    Serial,
    Parallel,
    Shadow,
}

fn batch_mode() -> BatchMode {
    static MODE: std::sync::OnceLock<BatchMode> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| match std::env::var("VG_RADIATION_BATCH").as_deref() {
        Ok("1") => BatchMode::Parallel,
        Ok("shadow") => BatchMode::Shadow,
        _ => BatchMode::Serial,
    })
}

// Resolve metric names once. Large pulses are infrequent but small pulses
// should not lock the registry once per stage. Times exclude DM-side effects.
struct TraceStats {
    cells: vg_core::metrics::Counter,
    targets: vg_core::metrics::Counter,
    batches: vg_core::metrics::Counter,
    input_ns: vg_core::metrics::Counter,
    trace_ns: vg_core::metrics::Counter,
    output_ns: vg_core::metrics::Counter,
}

fn trace_stats() -> &'static TraceStats {
    static STATS: std::sync::OnceLock<TraceStats> = std::sync::OnceLock::new();
    STATS.get_or_init(|| {
        let r = crate::metrics::registry();
        TraceStats {
            cells: r.counter("radiation.cells_received"),
            targets: r.counter("radiation.targets"),
            batches: r.counter("radiation.batch_requests"),
            input_ns: r.counter("radiation.input_ns"),
            trace_ns: r.counter("radiation.trace_ns"),
            output_ns: r.counter("radiation.output_ns"),
        }
    })
}

fn elapsed_ns(start: std::time::Instant) -> u64 {
    u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

/// One radiation pulse from (`x`, `y`, `z`): returns the path transmission
/// to each target in `targets` (a flat list of `x, y, z`), or -1 for targets
/// out of `range`, on another z-level or off the grid. Rays stop early once
/// the transmission drops below `threshold`.
/// @dm-signature (x: num, y: num, z: num, range: num, threshold: num, targets: list(num)) -> list
#[auxmacros::bind("/proc/radiation_pulse")]
fn radiation_pulse(
    x: HostValue,
    y: HostValue,
    z: HostValue,
    range: HostValue,
    threshold: HostValue,
    targets: HostValue,
) -> Result<HostValue> {
    let source = (coord(&x)?, coord(&y)?, coord(&z)?);
    let range = num(&range)?.max(0.0) as u32;
    let threshold = num(&threshold)?;
    let stats = trace_stats();
    let input = std::time::Instant::now();
    let flat = numbers(&targets)?;
    stats.input_ns.add(elapsed_ns(input));
    let count = flat.len() / 3;
    stats.targets.add(count as u64);
    let mode = batch_mode();
    let start = std::time::Instant::now();
    let mut result = vec![0.0; count];
    let mismatch = with_world(|w| {
        let layer = w.global::<RadiationLayer>().map_err(|e| eyre!("{e}"))?;
        let field = layer
            .0
            .as_ref()
            .ok_or_else(|| eyre!("radiation field used before radiation_set_cells"))?;
        // Beside a seam (a published connection within the pulse's square) the rays run over the source's seam window and targets past the
        // seam are placed by their offset in it; one thread, the window being the caller's.
        let source_cell = field.dims().index(source.0, source.1, source.2);
        let seam_range = range.min(field.dims().max_x().max(field.dims().max_y()));
        let seamed = source_cell.and_then(|c| {
            let grid = w.grid().ok()?;
            if !grid.has_ports_near(c, seam_range) {
                return None;
            }
            Some(EMP_WINDOW.with_borrow_mut(|window| {
                window.build(&grid, c, seam_range);
                let offsets = window.offsets();
                field.pulse_window(window, &offsets, range, threshold, &flat, &mut result);
            }))
        });
        if seamed.is_some() {
            stats.trace_ns.add(elapsed_ns(start));
            crate::metrics::registry().counter("radiation.seam_pulses").inc();
            return Ok(None);
        }
        // Only numeric slices and the borrowed, immutable field cross threads.
        // The host list and the world stay on the calling thread.
        let trace = |start: usize, out: &mut [f32]| {
            let triples = &flat[start * 3..(start + out.len()) * 3];
            field.pulse_packed(source, range, threshold, triples, out);
        };
        // On a 96x96 grid most short-range candidates miss. At 1024
        // targets the pool handoff cost more than the entire range-14 pulse.
        let min_chunks = if range < 32 { 32 } else { 4 };
        if mode == BatchMode::Serial || count < min_chunks * RAYS_PER_CHUNK || range < 8 {
            trace(0, &mut result);
        } else {
            stats.batches.inc();
            w.batch_mut(&mut result, RAYS_PER_CHUNK, trace);
        }
        stats.trace_ns.add(elapsed_ns(start));
        if mode == BatchMode::Shadow {
            let targets: Vec<_> = flat
                .chunks_exact(3)
                .map(|t| {
                    let c = |v: f32| (v as u32).wrapping_sub(1);
                    (c(t[0]), c(t[1]), c(t[2]))
                })
                .collect();
            let reference = field.pulse(source, range, threshold, &targets);
            let mismatch = result
                .iter()
                .zip(&reference)
                .enumerate()
                .find_map(|(i, (a, b))| (a.to_bits() != b.to_bits()).then_some((i, *a, *b)));
            result = reference;
            return Ok(mismatch);
        }
        Ok(None)
    })?;
    if mode == BatchMode::Shadow {
        crate::metrics::registry()
            .counter("radiation.shadow_pulses")
            .inc();
        if let Some((index, actual, expected)) = mismatch {
            crate::metrics::registry()
                .counter("radiation.shadow_mismatches")
                .inc();
            crate::world::report_dropped(eyre!(
                "radiation shadow mismatch source={source:?} target={index}/{count} actual={actual} expected={expected}"
            ));
        }
    }
    let output = std::time::Instant::now();
    let packed = number_list(&result)?;
    stats.output_ns.add(elapsed_ns(output));
    Ok(packed)
}

/// Every turf an EMP from `center` reaches and its severity, with the four band radii in `ranges` (non-decreasing): a flat list
/// `turf, severity, turf, severity, ...` in `block()` order over the square (row by row, x fastest). 1 heavy .. 4 harmless, `n.5` a coin
/// flip between `n` and `n + 1`. Clipped at the map edge on the epicentre's level; beside a seam (`vg_set_seam_links`) the square continues
/// onto the linked cells, each at the severity of its offset (`propagate::emp::falloff_cells`). Empty off the grid.
/// @dm-signature (center: /turf, ranges: list(num)) -> list
#[auxmacros::bind("/proc/emp_falloff_cells")]
fn emp_falloff_cells(center: HostValue, ranges: HostValue) -> Result<HostValue> {
    let cell = center.get_ref()?;
    let r = numbers(&ranges)?;
    if r.len() != 4 {
        bail!("emp_falloff_cells needs four ranges");
    }
    let band = |v: f32| v.max(0.0) as u32;
    let ranges = [band(r[0]), band(r[1]), band(r[2]), band(r[3])];
    let hits = with_world(|w| {
        let grid = w.grid().map_err(|e| eyre!("{e}"))?;
        Ok(EMP_WINDOW.with_borrow_mut(|window| emp::falloff_cells(&grid, cell, ranges, window)))
    })?;
    let mut out = Vec::with_capacity(hits.len() * 2);
    for (c, severity) in hits {
        out.push(HostValue::new_ref(HostType::Turf, c));
        out.push(HostValue::new_num(severity));
    }
    Ok(crate::held::hand_list(&out)?)
}

thread_local! {
    /// Capacity only: each EMP or radiation pulse beside a seam refills it from the live grid.
    static EMP_WINDOW: std::cell::RefCell<SeamWindow> = std::cell::RefCell::default();
}
