//! The field framework (`simulation.md` Â§1, roadmap R6): per-cell state on
//! the grid, exchanged across open faces by a pluggable, conservative flux.
//!
//! A field is two [`Domain`]s and one worker resource:
//! - the **cells**: a domain `K` implementing [`FieldKind`]. Its value is
//!   the per-cell state (energy; moles and energy; ...) and its commands are
//!   the sources and sinks DM submits. `Put`/`Take` move whole cells in and
//!   out, and R5 made `Take` report exactly what it removed;
//! - the **geometry**: [`Geometry<K>`], one [`Geom`] per cell with the
//!   capacity (heat capacity, volume) and the reservoir flag. DM changes it
//!   with [`GeomCmd`]s, so geometry goes through the same commands,
//!   overlay, views and replay as everything else;
//! - the **blocked faces** come from the world's one [`Grid`], layer
//!   [`FieldKind::BLOCK`] (a door closing is one grid write, seen by every
//!   field on that layer). A field registered without a grid falls back to
//!   the per-cell [`Geom::blocked`], which the hosts that predate the grid
//!   still write; they move to the grid when they port
//!   (`rust_architecture.md` Â§8);
//! - [`FieldState<K>`]: active chunks, the reservoir ledger and statistics.
//!
//! [`add_field`] registers all three and a `field:<name>` frame task that
//! runs after the apply tasks and before the watch task, so R5 watches on
//! the cells domain (declared with [`channels!`](crate::channels)) see the
//! frame's result.
//!
//! # One step
//! 1. **Wake.** Every chunk of the cells or geometry store that is not the
//!    same allocation as at the end of the previous step was written by a
//!    command (or by another task) and wakes. No command list is needed: an
//!    untouched chunk is still shared with the last snapshot.
//! 2. **Sub-steps.** The largest [`FieldKind::stiffness`] over live edges
//!    gives `n = ceil(dt * faces * stiffness)` sub-steps (clamped to
//!    [`FieldConfig::max_substeps`]), the monotone bound of the explicit
//!    scheme.
//! 3. **Flux, then apply.** An edge is *live* when either end's chunk is
//!    active. Each chunk computes the flux of the live edges on its East,
//!    North and Up faces from the sub-step's starting snapshot, in parallel.
//!    Each cell then applies `-F` for its own edges and `+F` for the edges
//!    owned by its West, South and Down neighbours, in a fixed order, in
//!    parallel by chunk. Every flux is computed once and applied once with
//!    each sign: conservation holds by construction, and no sum depends on
//!    the thread count.
//! 4. **Sleep.** A chunk stays active only if one of its live edges was not
//!    [`settled`](FieldKind::settled) on the last sub-step (both ends
//!    wake, which is how activity spreads to a sleeping neighbour), or its
//!    [`local`](FieldKind::local) step asked to stay awake. Sleeping chunks
//!    are never written, so they stay shared with every published view.
//!
//! # Reservoirs and capacity
//! A cell with capacity 0 (or NaN) is not part of the field: it has no
//! edges, and whatever it holds stays put. A **reservoir** cell (space, a
//! planet's atmosphere) exchanges through its edges but is never changed by
//! them; what flows into reservoirs is added to [`FieldState::ledger`], so
//! `sum over non-reservoir cells + ledger` is constant (to rounding) apart
//! from commands.

pub mod kernel;
pub mod law;
pub mod toy;

use std::fmt;
use std::marker::PhantomData;
use std::sync::atomic::{AtomicBool, Ordering};

use rayon::prelude::*;

use crate::cow::{ChunkLayout, CowStore};
use crate::frame::{Res, Task};
use crate::grid::{BlockKind, CHUNK_EDGE, Dir, Face, Grid, GridDims};
use crate::owner::{Applied, Domain, DomainKey};
use crate::sim::SimBuilder;

/// The geometry of one field cell.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Geom {
    /// Heat capacity, volume, ...: intensive = amount / capacity. 0 means
    /// the cell is not part of the field.
    pub capacity: f32,
    /// Faces this cell blocks (a face is open only if neither side blocks
    /// it), for a field without a [`Grid`]; with one, the grid's layer is
    /// used as well.
    pub blocked: Dir,
    /// Exchanges but never changes (space, a planet's atmosphere).
    pub reservoir: bool,
}

impl Geom {
    #[must_use]
    pub const fn cell(capacity: f32) -> Self {
        Self {
            capacity,
            blocked: Dir::NONE,
            reservoir: false,
        }
    }

    #[must_use]
    pub const fn reservoir(capacity: f32) -> Self {
        Self {
            capacity,
            blocked: Dir::NONE,
            reservoir: true,
        }
    }

    /// Whether the cell takes part in the field.
    #[must_use]
    pub fn is_node(&self) -> bool {
        self.capacity > 0.0
    }

    /// `1 / capacity`, 0 for a reservoir.
    #[must_use]
    pub fn inv_capacity(&self) -> f32 {
        if self.reservoir {
            0.0
        } else {
            1.0 / self.capacity
        }
    }
}

/// A geometry command.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum GeomCmd {
    Capacity(f32),
    Blocked(Dir),
    Reservoir(bool),
}

/// The geometry domain of field `K`.
pub struct Geometry<K>(PhantomData<fn() -> K>);

impl<K: FieldKind> Domain for Geometry<K> {
    type Value = Geom;
    type Command = GeomCmd;
    const NAME: &'static str = K::GEOMETRY_NAME;

    fn apply(value: &mut Geom, cmd: &GeomCmd) -> Applied {
        match *cmd {
            GeomCmd::Capacity(c) => value.capacity = c,
            GeomCmd::Blocked(m) => value.blocked = Dir(m.0 & Dir::ALL.0),
            GeomCmd::Reservoir(r) => value.reservoir = r,
        }
        Applied::default()
    }
}

/// One side of an edge.
#[derive(Debug)]
pub struct Side<'a, V> {
    pub cell: &'a V,
    pub capacity: f32,
    /// `1 / capacity`, 0 for a reservoir.
    pub inv_capacity: f32,
    pub reservoir: bool,
    /// The largest fraction of this cell one edge may remove: one over the
    /// faces a cell has in this grid (infinite for a reservoir). See
    /// [`kernel`].
    pub share: f32,
}

impl<V> Clone for Side<'_, V> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<V> Copy for Side<'_, V> {}

/// The physics of a field. The cells domain itself implements it; its
/// `Domain::apply` is the source/sink command set.
pub trait FieldKind: Domain {
    /// The name of the geometry domain (e.g. `"heat_geometry"`).
    const GEOMETRY_NAME: &'static str;
    /// How many conserved quantities [`totals`](Self::totals) reports.
    const QUANTITIES: usize;
    /// Global totals may grow as species are registered. Per-chunk ledgers
    /// stay at the fixed prefix and carry only the extra quantities present.
    fn quantity_count() -> usize {
        Self::QUANTITIES
    }
    /// Requested implicit integration rate for an open face, in Hz.
    /// Zero accepts the full worker interval.
    fn bulk_hz(_gap: f32) -> u32 {
        0
    }

    /// Optional diagnostic census. The worker invokes this only when
    /// VG_FIELD_PROFILE is explicitly enabled, outside measured intervals.
    fn profile(_cells: &CowStore<Self::Value>, _geom: &CowStore<Geom>) {}
    fn extra_totals(_flux: &Self::Flux, _out: &mut Vec<(usize, f64)>) {}
    /// Canonicalize at the publication boundary, after opposing transfers
    /// have cancelled. Return exactly the amounts discarded by this step.
    fn prune(_cell: &mut Self::Value) -> Option<Self::Flux> {
        None
    }

    /// The conserved quantities' names, in [`totals`](Self::totals) order,
    /// for the driver's conservation check (empty: not checked).
    const QUANTITY_NAMES: &'static [&'static str] = &[];
    /// The [`Grid`] block layer this field's faces follow.
    const BLOCK: BlockKind = BlockKind::Air;
    /// Detached hull faces exchange this field with a default-value reservoir.
    const VENTS_TO_SPACE: bool = false;
    /// What crosses an edge. `-F` must undo `F`, and `+` must add
    /// componentwise: a cell's fluxes are summed first and applied once,
    /// so small fluxes are not each rounded against a large content.
    type Flux: Clone
        + Default
        + Send
        + Sync
        + std::ops::Neg<Output = Self::Flux>
        + std::ops::Add<Output = Self::Flux>;

    /// The flux from `a` to `b` over `dt` seconds. Pure and deterministic.
    fn flux(a: Side<'_, Self::Value>, b: Side<'_, Self::Value>, dt: f32) -> Self::Flux;
    /// Adds `flux` to `cell` (it receives `-F` as the `a` side).
    fn apply_flux(cell: &mut Self::Value, flux: Self::Flux);
    /// Validate and apply a prospective all-or-nothing transfer on scratch.
    fn reserve(cell: &mut Self::Value, command: &Self::Command) -> bool {
        Self::apply(cell, command).shortfall == 0.0
    }

    /// Whether the edge may sleep.
    fn settled(a: Side<'_, Self::Value>, b: Side<'_, Self::Value>) -> bool;
    /// The edge's stiffness in 1/s (see [`kernel`]); 0 needs no sub-steps.
    fn stiffness(_a: Side<'_, Self::Value>, _b: Side<'_, Self::Value>) -> f32 {
        0.0
    }
    /// Per-cell local physics (reactions) once per frame on active cells.
    /// Returns whether the cell must stay awake.
    fn local(_cell: &mut Self::Value, _capacity: f32, _dt: f32) -> bool {
        false
    }
    /// Keep the chunk in the post-step law pass if fresh derived values
    /// still require publication, even when the edges have just settled.
    fn pending_event(_cell: &Self::Value) -> bool {
        false
    }
    /// A reservoir cell's own dynamics, once per frame on active cells (a
    /// planet's atmosphere returning to its baseline after DM disturbed it;
    /// the flux never changes a reservoir). Returns whether the cell must
    /// stay awake. Reservoirs are outside the conserved totals (their
    /// inflow is the field's ledger), so this may change them freely.
    fn relax(_cell: &mut Self::Value, _capacity: f32, _dt: f32) -> bool {
        false
    }
    /// Whether a cell's change over one step is rounding noise. A chunk
    /// whose cells are all quiet sleeps even with an edge above its
    /// `settled` threshold: in `f32`, a nearly linear profile can reach a
    /// fixed point (or a limit cycle a few ulps wide) where every net flux
    /// rounds away. The default is exact equality.
    fn quiet(before: &Self::Value, after: &Self::Value) -> bool {
        before == after
    }
    /// Whether the field runs each edge on its own sub-step cadence (multi-rate; see `FieldState::advance`). Off (the default) runs
    /// every edge every sub-step. The gas field keeps it off: its bulk flow couples the edges through pressure, and events that read
    /// a cell a few steps after a large write (a reaction) are sensitive to the timing.
    const MULTIRATE: bool = false;
    /// The most steps the field may take as one advance of that many steps' time, while everything awake is slow. 1 (the default)
    /// is the exact scheme. A field that sets more also sets [`STRIDE_TOLERANCE`](Self::STRIDE_TOLERANCE) and
    /// [`relative_change`](Self::relative_change); see [`FieldState::step`].
    const MAX_STRIDE: u32 = 1;
    /// The largest relative change of any cell ([`relative_change`](Self::relative_change)) one strided advance may make.
    /// The stride is chosen so that the measured rate times the stride stays under it, so the error of one advance (second order
    /// in this number) and the staleness of a read between advances are both bounded by it.
    const STRIDE_TOLERANCE: f32 = 0.0;
    /// How much `after` differs from `before`, relative to the cell's own size (0: identical). Infinite (the default) is never slow.
    fn relative_change(_before: &Self::Value, _after: &Self::Value) -> f32 {
        f32::INFINITY
    }
    /// Refreshes cached intensive values (a temperature a channel reads)
    /// after a step, on every cell of a touched chunk. Must not change
    /// conserved quantities.
    fn refresh(_cell: &mut Self::Value, _capacity: f32) {}
    /// Adds the cell's conserved quantities into `out` (`QUANTITIES` long).
    fn totals(cell: &Self::Value, out: &mut [f64]);
    /// Adds a flux's conserved quantities into `out`.
    fn flux_totals(flux: &Self::Flux, out: &mut [f64]);

    /// Implicit bulk flow ([`FieldState::implicit_bulk`]): a potential that relaxes toward equal between neighbours with conductance
    /// [`bulk_conductance`](Self::bulk_conductance), solved backward in time once per advance (stable at any gap and step), its moves
    /// then applied as fluxes. Off by default; a field that turns it on leaves the bulk part out of [`flux`](Self::flux) and
    /// [`stiffness`](Self::stiffness).
    const IMPLICIT_BULK: bool = false;
    /// The cell's potential and its slope in the moved amount (`p` and `dp/dn`; a slope of 0 holds the potential fixed, a reservoir).
    fn bulk_potential(_side: Side<'_, Self::Value>) -> (f32, f32) {
        (0.0, 0.0)
    }
    /// Amount moved per second per unit potential difference, at a potential gap of `gap` (an edge's gap when the advance starts).
    fn bulk_conductance(_gap: f32) -> f32 {
        0.0
    }
    /// What a cell holds of the moved amount (its moles): the most its edges together may give in one advance.
    fn bulk_held(_cell: &Self::Value) -> f32 {
        0.0
    }
    /// The flux that moves `amount` from `a` to `b` (negative: from `b` to `a`), in the giving side's proportions.
    fn bulk_move(_a: Side<'_, Self::Value>, _b: Side<'_, Self::Value>, _amount: f32) -> Self::Flux {
        Self::Flux::default()
    }
}

/// Field options.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FieldConfig {
    /// Simulated seconds per frame.
    pub dt: f32,
    /// Upper bound on sub-steps per frame (beyond it kernels' clamps keep
    /// the scheme bounded, but not monotone).
    pub max_substeps: u32,
}

impl Default for FieldConfig {
    fn default() -> Self {
        Self {
            dt: 1.0,
            max_substeps: 16,
        }
    }
}

/// Per-step statistics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FieldStats {
    pub steps: u64,
    /// Sub-steps of the last step.
    pub substeps: u32,
    /// Chunks active at the start of the last step.
    pub active_chunks: u32,
    /// Chunks written by the last step.
    pub touched_chunks: u32,
    /// Live edges computed per sub-step in the last step.
    pub live_edges: u32,
    /// Chunks woken at the start of the last step because their cells changed since the previous step (a write from outside the field).
    pub woke_cells: u32,
    /// Chunks woken at the start of the last step by a geometry change.
    pub woke_geom: u32,
    /// Chunks woken at the start of the last step by a change of the grid's blocked layer.
    pub woke_grid: u32,
    /// Chunks the last step kept awake because an edge was unsettled (after the quiet filter).
    pub kept_edges: u32,
    /// Chunks the last step kept awake because a cell's local step or a reservoir's relax asked to.
    pub kept_local: u32,
    /// Dense chunks the last step stored as one value or freed (they went to sleep exactly uniform).
    pub compacted_chunks: u32,
    /// Live edges of the last step that ran on a coarser cadence than the sub-step grid (multi-rate), and the grid's sub-steps.
    pub slow_edges: u32,
    /// Live edges of the last step in all (each counted once, not per sub-step).
    pub edges: u32,
    /// The cell at the stiffest edge of the last advance and that edge's stiffness in thousandths per second: what sets `substeps` for the whole field.
    pub stiffest_cell: u32,
    pub stiffest_milli: u32,
    /// The chunk with the largest write from outside at the last step and its relative size in millionths: what reset the stride (0 when the field does not stride).
    pub outside_chunk: u32,
    pub outside_ppm: u32,
    /// Gauss-Seidel sweeps the last implicit bulk solve took ([`FieldKind::IMPLICIT_BULK`]).
    pub implicit_sweeps: u32,
    /// Pressure integrations in this frame and peak requested cadence.
    pub bulk_steps: u32,
    pub peak_bulk_hz: u32,
    /// Steps the field takes per advance now (1: every step advances).
    pub stride: u32,
    /// Steps skipped (owed to the next advance) so far.
    pub skipped_steps: u64,
    /// Times the stride changed so far.
    pub stride_changes: u64,
    /// The largest per-step relative change of the last advance, in millionths (0 when the field does not stride).
    pub rate_ppm: u32,
}

/// Cumulative wall microseconds of the step's parts since the field was built: the chunk lists and stiffness, the flux of the
/// sub-steps, writing the fluxes, the quiet filter, and local physics. Wall time, so apart from [`FieldStats`] (which is deterministic).
#[derive(Clone, Copy, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FieldTimes {
    pub setup: u64,
    pub flux: u64,
    pub apply: u64,
    pub quiet: u64,
    pub local: u64,
}

/// An edge across a rotated connection carries `ROTATED_AXIS + face` (its
/// owner's face) as its axis: it always crosses through the remote list,
/// keyed by owner face, so it never aliases an aligned strip entry.
const ROTATED_AXIS: usize = 3;

/// The positive faces a chunk owns the edges of, with their opposites.
const AXES: [(Face, Face); 3] = [
    (Face::East, Face::West),
    (Face::North, Face::South),
    (Face::Up, Face::Down),
];

/// Worker-side state of a field.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(bound(serialize = "K::Value: serde::Serialize", deserialize = "K::Value: serde::Deserialize<'de>")))]
pub struct FieldState<K: FieldKind> {
    dims: GridDims,
    layout: ChunkLayout,
    config: FieldConfig,
    faces: f32,
    active: Vec<bool>,
    last_cells: Option<CowStore<K::Value>>,
    last_geom: Option<CowStore<Geom>>,
    /// Geometry-only target eligibility. Reservoir-only chunks still own edges.
    writable: Vec<bool>,
    ledger: Vec<f64>,
    trace_losses: Vec<f64>,
    stats: FieldStats,
    times: FieldTimes,
    /// The grid layer revision as of the last step.
    grid_seen: u64,
    port_seen: u64,
    port_chunks: Vec<usize>,
    /// Steps per advance while everything awake is slow (see [`FieldKind::MAX_STRIDE`]).
    stride: u32,
    /// The cap on `stride` ([`FieldKind::MAX_STRIDE`] unless the host lowered it; 1 is the exact scheme).
    stride_cap: u32,
    /// Steps taken since the last advance, this one included.
    owed: u32,
    owed_seconds: f32,
    /// Whether edges run on their own sub-step cadence (see `advance`); off is the exact scheme.
    multirate: bool,
}

impl<K: FieldKind> fmt::Debug for FieldState<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FieldState")
            .field("kind", &K::NAME)
            .field("stats", &self.stats)
            .field("ledger", &self.ledger)
            .finish_non_exhaustive()
    }
}

/// Summed fluxes for a run of cells, allocated on the first write (most
/// owner chunks on a station map are space; a full-size buffer for each was
/// most of the first frames' transient heap, Phase 4b).
struct Strip<F> {
    sum: Vec<F>,
    /// Whether any edge reached the cell (an untouched cell is not written).
    hit: Vec<bool>,
}

impl<F: Clone + Default + std::ops::Add<Output = F>> Strip<F> {
    const fn new() -> Self {
        Self {
            sum: Vec::new(),
            hit: Vec::new(),
        }
    }

    fn add(&mut self, len: usize, at: usize, f: F) {
        if self.sum.is_empty() {
            self.sum = vec![F::default(); len];
            self.hit = vec![false; len];
        }
        if self.hit[at] {
            self.sum[at] = std::mem::take(&mut self.sum[at]) + f;
        } else {
            self.sum[at] = f;
            self.hit[at] = true;
        }
    }

    fn get(&self, at: usize) -> Option<F> {
        self.hit
            .get(at)
            .copied()
            .unwrap_or(false)
            .then(|| self.sum[at].clone())
    }
}

/// Fluxes of one owner chunk for one sub-step, already summed per receiving
/// cell: one value per cell of the chunk, plus the edges that leave it
/// across its east and north faces (keyed by the source cell's row or
/// column) and its vertical faces (keyed by the source cell). One summed
/// flux per cell instead of one per cell and axis: a third of the old
/// per-owner buffer, and the vertical strip only where air crosses levels.
struct ChunkFlux<F> {
    net: Strip<F>,
    east: Strip<F>,
    north: Strip<F>,
    up: Strip<F>,
    // A remote planar edge may start inside a chunk. A strip indexed by
    // column or row would alias a different edge on the actual boundary.
    remote: Vec<(usize, usize, F)>,
    ledger: Vec<f64>,
    extra: Vec<(usize, f64)>,
    wake: Vec<usize>,
    live: u32,
}

impl<F: Clone + Default + std::ops::Add<Output = F>> ChunkFlux<F> {
    fn interior_crossing(axis: usize, source: usize) -> bool {
        let edge = CHUNK_EDGE as usize;
        match axis {
            0 => source % edge != edge - 1,
            1 => source / edge != edge - 1,
            2 => false,
            _ => true,
        }
    }

    /// What the edges leaving this chunk along `axis` from its local cell
    /// `source` carry into the neighbouring chunk.
    fn crossing(&self, axis: usize, source: usize) -> Option<F> {
        if Self::interior_crossing(axis, source) {
            return self
                .remote
                .iter()
                .find(|&&(a, i, _)| (a, i) == (axis, source))
                .map(|entry| entry.2.clone());
        }
        match axis {
            0 => self.east.get(source / CHUNK_EDGE as usize),
            1 => self.north.get(source % CHUNK_EDGE as usize),
            _ => self.up.get(source),
        }
    }
}

impl<K: FieldKind> FieldState<K> {
    #[must_use]
    pub fn new(dims: GridDims, config: FieldConfig) -> Self {
        let layout = ChunkLayout::spatial(dims);
        let faces = [dims.max_x(), dims.max_y(), dims.max_z()]
            .iter()
            .filter(|&&n| n > 1)
            .count()
            * 2;
        Self {
            dims,
            layout,
            config,
            #[allow(clippy::cast_precision_loss)]
            faces: faces.max(1) as f32,
            active: vec![false; layout.chunk_count()],
            last_cells: None,
            last_geom: None,
            writable: vec![false; layout.chunk_count()],
            ledger: vec![0.0; K::quantity_count()],
            trace_losses: vec![0.0; K::quantity_count()],
            stats: FieldStats::default(),
            times: FieldTimes::default(),
            grid_seen: 0,
            port_seen: 0,
            port_chunks: Vec::new(),
            stride: 1,
            stride_cap: K::MAX_STRIDE,
            owed: 0,
            owed_seconds: 0.0,
            multirate: K::MULTIRATE,
        }
    }

    #[must_use]
    pub const fn layout(&self) -> ChunkLayout {
        self.layout
    }

    #[must_use]
    pub const fn config(&self) -> FieldConfig {
        self.config
    }

    pub fn set_config(&mut self, config: FieldConfig) {
        self.config = config;
    }

    /// Turns the multi-rate sub-step cadence off (every edge every sub-step: the exact scheme) or on (only a field that sets
    /// [`FieldKind::MULTIRATE`] has it by default).
    pub fn set_multirate(&mut self, on: bool) {
        self.multirate = on;
    }

    /// Lowers (or restores, up to [`FieldKind::MAX_STRIDE`]) the stride cap; 1 runs the exact scheme.
    pub fn set_stride_cap(&mut self, cap: u32) {
        self.stride_cap = cap.clamp(1, K::MAX_STRIDE.max(1));
        if self.stride > self.stride_cap {
            self.stride = self.stride_cap;
        }
    }

    #[must_use]
    pub const fn times(&self) -> FieldTimes {
        self.times
    }

    /// Both at once, for the host's metrics.
    pub const fn stats_and_times(&self) -> (FieldStats, FieldTimes) {
        (self.stats, self.times)
    }

    #[must_use]
    pub const fn stats(&self) -> FieldStats {
        self.stats
    }

    /// Numerical losses, also included in the cumulative ledger.
    #[must_use]
    pub fn trace_losses(&self) -> &[f64] {
        &self.trace_losses
    }

    /// Net conserved quantities that flowed into reservoirs or trace sinks.
    #[must_use]
    pub fn ledger(&self) -> &[f64] {
        &self.ledger
    }

    #[must_use]
    pub fn is_active(&self, chunk: usize) -> bool {
        self.active.get(chunk).copied().unwrap_or(false)
    }

    /// Active chunks, in chunk order.
    pub fn active_chunks(&self) -> impl Iterator<Item = usize> + '_ {
        self.active
            .iter()
            .enumerate()
            .filter_map(|(i, &a)| a.then_some(i))
    }

    /// Wakes the chunk holding `cell` (for tasks that write cells directly;
    /// commands are detected on their own).
    pub fn wake_cell(&mut self, cell: u32) {
        if let Some((chunk, _)) = self.layout.locate(cell) {
            self.active[chunk] = true;
        }
    }

    pub fn wake_all(&mut self) {
        self.active.fill(true);
    }

    /// Sum of every non-reservoir cell's conserved quantities.
    #[must_use]
    pub fn totals(cells: &CowStore<K::Value>, geom: &CowStore<Geom>) -> Vec<f64> {
        let mut out = vec![0.0; K::quantity_count()];
        let layout = cells.layout();
        for chunk in 0..layout.chunk_count() {
            let Some(values) = cells.chunk(chunk) else {
                continue;
            };
            for (i, v) in values.iter().enumerate() {
                let Some(index) = layout.index_of(chunk, i) else {
                    continue;
                };
                if !geom.with(index, |g| g.reservoir).unwrap_or(false) {
                    K::totals(v, &mut out);
                }
            }
        }
        out
    }

    /// Face-neighbour chunks of `chunk`, in [`Face::ALL`] order. `Up`/`Down`
    /// follow `grid`'s z-links when it has any (the same origin-cell
    /// traversal [`Geo::neighbor`] uses for individual cells): a z-linked
    /// pair is rarely chunk-adjacent in flat index space (an expedition
    /// site's z can be far from the station's), so without this a linked
    /// pair's flux (already correct once [`Geo::neighbor`] is fixed) would
    /// never wake or even visit the other side's chunk.
    fn chunk_neighbors(&self, chunk: usize, grid: Option<&Grid>) -> [Option<usize>; 6] {
        let Some(origin) = self.layout.index_of(chunk, 0) else {
            return [None; 6];
        };
        let Some((x, y, z)) = self.dims.coords(origin) else {
            return [None; 6];
        };
        let at = |x: Option<u32>, y: Option<u32>, z: Option<u32>| {
            let index = self.dims.index(x?, y?, z?)?;
            self.layout.locate(index).map(|(c, _)| c)
        };
        // The z links' neighbour, never a connection's: a vertical connection on the origin cell (a page over a page on one backing level) is one
        // cell's edge, found through `Grid::owned_links` like any distant pair, while the chunk's other cells still meet the z link's chunk.
        let vertical = |face: Face| match grid {
            Some(g) => g
                .base_neighbor(origin, face)
                .and_then(|i| self.layout.locate(i).map(|(c, _)| c)),
            None => at(
                Some(x),
                Some(y),
                if face == Face::Up {
                    z.checked_add(1)
                } else {
                    z.checked_sub(1)
                },
            ),
        };
        Face::ALL.map(|face| match face {
            Face::North => at(Some(x), y.checked_add(CHUNK_EDGE), Some(z)),
            Face::South => at(Some(x), y.checked_sub(CHUNK_EDGE), Some(z)),
            Face::East => at(x.checked_add(CHUNK_EDGE), Some(y), Some(z)),
            Face::West => at(x.checked_sub(CHUNK_EDGE), Some(y), Some(z)),
            Face::Up | Face::Down => vertical(face),
        })
    }

    /// The chunks a shifted vertical link reaches from `chunk` besides its
    /// origin cell's ([`Grid::has_shifted_links`]): a deck whose origin is not
    /// the one below it meets a chunk's footprint across up to four chunks,
    /// found as the vertical neighbours of the chunk's four corner cells.
    /// Empty when no link is shifted (the common case: one chunk, which
    /// [`Self::chunk_neighbors`] names).
    fn shifted_vertical_chunks(&self, chunk: usize, grid: Option<&Grid>) -> Vec<(Face, usize)> {
        let Some(g) = grid.filter(|g| g.has_shifted_links()) else {
            return Vec::new();
        };
        let Some((x, y, z)) = self.layout.index_of(chunk, 0).and_then(|o| self.dims.coords(o)) else {
            return Vec::new();
        };
        let last_x = (x + CHUNK_EDGE - 1).min(self.dims.max_x().saturating_sub(1));
        let last_y = (y + CHUNK_EDGE - 1).min(self.dims.max_y().saturating_sub(1));
        let mut out = Vec::new();
        for (cx, cy) in [(x, y), (last_x, y), (x, last_y), (last_x, last_y)] {
            let Some(corner) = self.dims.index(cx, cy, z) else {
                continue;
            };
            for face in [Face::Up, Face::Down] {
                if let Some(c) = g.base_neighbor(corner, face).and_then(|i| self.layout.locate(i).map(|(c, _)| c))
                    && !out.contains(&(face, c))
                {
                    out.push((face, c));
                }
            }
        }
        out
    }

    /// Runs one frame: wake chunks changed since the last step, sub-step
    /// the active region, put settled chunks to sleep.
    ///
    /// # Panics
    /// If the stores' layouts do not match this field's.
    pub fn step(
        &mut self,
        cells: &mut CowStore<K::Value>,
        geom: &CowStore<Geom>,
        grid: Option<&Grid>,
    ) {
        assert_eq!(cells.layout(), self.layout, "cells layout mismatch");
        assert_eq!(geom.layout(), self.layout, "geometry layout mismatch");
        self.stats.woke_cells = 0;
        self.stats.woke_geom = 0;
        self.stats.woke_grid = 0;
        if let Some(g) = grid {
            if self.port_seen != g.port_revision {
                // Wake both the removed and the newly paired faces, even if
                // the ports changed several times between worker snapshots.
                let mut current: Vec<_> = g
                    .port_faces()
                    .filter_map(|(cell, _, _)| self.layout.locate(cell).map(|p| p.0))
                    .collect();
                current.sort_unstable();
                current.dedup();
                for &chunk in self.port_chunks.iter().chain(&current) {
                    if !self.active[chunk] {
                        self.active[chunk] = true;
                    }
                }
                self.stats.woke_grid += 1;
                self.port_chunks = current;
                self.port_seen = g.port_revision;
            }
            let revision = g.layer(K::BLOCK).revision();
            if revision != self.grid_seen {
                for chunk in 0..self.layout.chunk_count() {
                    let changed = self
                        .layout
                        .index_of(chunk, 0)
                        .is_some_and(|cell| g.blocked_revision(K::BLOCK, cell) > self.grid_seen);
                    if changed {
                        self.active[chunk] = true;
                        self.stats.woke_grid += 1;
                    }
                }
                self.grid_seen = revision;
            }
        }
        // The largest relative size of a write from outside since the last advance (only measured when the field may stride: a
        // coupling that nudges a few cells every step is not an event, a big write is).
        let mut outside = 0.0f32;
        // An unchanged geometry chunk cannot gain or lose a writable cell.
        // Keep this alongside last_geom, independent of activity and grid blocks.
        let writable = |chunk| {
            geom.chunk(chunk)
                .is_some_and(|g| g.iter().any(|cell| cell.is_node() && !cell.reservoir))
        };
        match &self.last_cells {
            Some(last) => {
                for chunk in cells.chunks_differing_from(last) {
                    self.active[chunk] = true;
                    self.stats.woke_cells += 1;
                    if self.stride_cap > 1 {
                        let change = self.max_relative_change(cells, last, &[chunk]);
                        if !(change <= outside) {
                            self.stats.outside_chunk = u32::try_from(chunk).unwrap_or(u32::MAX);
                        }
                        outside = outside.max(change);
                    }
                }
            }
            // First step: every chunk that has geometry (a chunk without it
            // has no field nodes, so nothing to step).
            None => {
                for (chunk, active) in self.active.iter_mut().enumerate() {
                    *active = geom.chunk(chunk).is_some();
                    self.writable[chunk] = *active && writable(chunk);
                }
            }
        }
        if let Some(last) = &self.last_geom {
            for chunk in geom.chunks_differing_from(last) {
                self.writable[chunk] = writable(chunk);
                self.active[chunk] = true;
                self.stats.woke_geom += 1;
            }
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        {
            self.stats.outside_ppm = if outside.is_finite() {
                (outside * 1.0e6).min(4.0e9) as u32
            } else {
                u32::MAX
            };
        }
        let woke = self.stats.woke_geom + self.stats.woke_grid > 0
            || self.last_cells.is_none()
            || (self.stats.woke_cells > 0
                && (self.stride_cap <= 1 || !(outside <= K::STRIDE_TOLERANCE)));
        self.owed += 1;
        self.owed_seconds += self.config.dt;
        self.stats.bulk_steps = 0;
        self.stats.peak_bulk_hz = 0;
        self.stats.implicit_sweeps = 0;
        if self.stride_cap > 1 && !woke && self.owed < self.stride {
            // Everything awake is slow and nothing was written from outside: this step's time is owed to the advance `stride` steps in.
            self.stats.skipped_steps += 1;
            self.stats.substeps = 0;
            return;
        }
        // A wake cancels the stride immediately without losing deferred time.
        let steps = self.owed;
        self.owed = 0;
        let geo = Geo {
            store: geom,
            grid,
            kind: K::BLOCK,
        };
        #[allow(clippy::cast_precision_loss)]
        let dt = std::mem::take(&mut self.owed_seconds);
        // Change detection has consumed the previous snapshots. Keep them
        // across skipped strides, but release them before making new ones.
        self.last_cells = None;
        self.last_geom = None;
        self.advance(cells, &geo, dt, steps, woke);
        self.last_cells = Some(cells.snapshot());
        self.last_geom = Some(geom.snapshot());
    }

    #[allow(clippy::too_many_lines)]
    fn advance(
        &mut self,
        cells: &mut CowStore<K::Value>,
        geom: &Geo<'_>,
        dt: f32,
        steps: u32,
        woke: bool,
    ) {
        self.stats.steps += 1;
        let quantities = K::quantity_count();
        self.ledger.resize(quantities, 0.0);
        self.trace_losses.resize(quantities, 0.0);
        let mut lap = std::time::Instant::now();
        let take = |lap: &mut std::time::Instant| {
            let us = u64::try_from(lap.elapsed().as_micros()).unwrap_or(u64::MAX);
            *lap = std::time::Instant::now();
            us
        };
        let count = self.active.iter().filter(|&&a| a).count();
        self.stats.active_chunks = u32::try_from(count).unwrap_or(u32::MAX);
        if count == 0 {
            self.set_stride(1, 0.0);
            self.stats.substeps = 0;
            self.stats.touched_chunks = 0;
            self.stats.live_edges = 0;
            return;
        }
        // Owners hold live edges on their positive faces; targets receive.
        let chunks = self.layout.chunk_count();
        let mut owner = vec![false; chunks];
        let mut target = vec![false; chunks];
        for (chunk, _) in self.active.iter().enumerate().filter(|(_, a)| **a) {
            owner[chunk] = true;
            target[chunk] = true;
            for (face, nb) in Face::ALL.iter().zip(self.chunk_neighbors(chunk, geom.grid)) {
                if let Some(nb) = nb {
                    target[nb] = true;
                    if matches!(face, Face::West | Face::South | Face::Down) {
                        owner[nb] = true;
                    }
                }
            }
            for (face, nb) in self.shifted_vertical_chunks(chunk, geom.grid) {
                target[nb] = true;
                if face == Face::Down {
                    owner[nb] = true;
                }
            }
        }
        // Distant paired faces are also chunk neighbours. The positive
        // side owns the flux, even if only the negative side was awake.
        let mut port_targets = Vec::new();
        if let Some(grid) = geom.grid {
            for (source, _, dest) in grid.owned_links() {
                let (Some((a, _)), Some((b, _))) =
                    (self.layout.locate(source), self.layout.locate(dest))
                else {
                    continue;
                };
                if a != b && (self.active[a] || self.active[b]) {
                    owner[a] = true;
                    target[a] = true;
                    target[b] = true;
                    port_targets.push(b);
                }
            }
        }
        // Only chunks with field nodes own edges (an edge needs a node at
        // both ends), and only chunks with a non-reservoir node are ever
        // written. Listing a chunk as a target allocates it, so a chunk of
        // pure reservoir (space) or no geometry at all must not be listed:
        // stepping everything once allocated every chunk of the grid.
        let owners: Vec<usize> = (0..chunks)
            .filter(|&c| owner[c] && geom.store.chunk(c).is_some())
            .collect();
        let targets: Vec<usize> = (0..chunks)
            .filter(|&c| target[c] && self.writable[c])
            .collect();
        let mut slot = vec![u32::MAX; chunks];
        for (i, &c) in owners.iter().enumerate() {
            slot[c] = u32::try_from(i).expect("chunk count fits u32");
        }
        self.stats.touched_chunks = u32::try_from(targets.len()).unwrap_or(u32::MAX);

        let (mut stiffness, mut live_edges) = {
            let this = &*self;
            let cells = &*cells;
            let per_chunk: Vec<(f32, Vec<LiveEdge>)> = owners
                .par_iter()
                .map(|&c| this.chunk_stiffness(c, cells, geom))
                .collect();
            let stiffness = per_chunk.iter().map(|(s, _)| *s).fold(0.0, f32::max);
            (
                stiffness,
                per_chunk.into_iter().map(|(_, e)| e).collect::<Vec<_>>(),
            )
        };
        // A detached edge has no peer tile. Feed its vacuum reservoir to
        // both solvers without connecting the ship to its storage berth.
        if let Some(grid) = geom.grid.filter(|_| K::VENTS_TO_SPACE) {
            for (a, face) in grid.vacuum_faces() {
                let Some((chunk, i)) = self.layout.locate(a) else {
                    continue;
                };
                if !self.active[chunk] {
                    continue;
                }
                let ga = geom.store.get(a).unwrap_or_default();
                if !ga.is_node() || ga.reservoir || geom.blocked(a, &ga).contains(face) {
                    continue;
                }
                let gb = Geom::reservoir(ga.capacity);
                let stiff = cells
                    .with(a, |v| {
                        K::stiffness(
                            side(v, ga, self.faces),
                            side(&K::Value::default(), gb, self.faces),
                        )
                    })
                    .unwrap_or(0.0);
                stiffness = stiffness.max(stiff);
                live_edges[slot[chunk] as usize].push(LiveEdge {
                    i: u8::try_from(i).expect("16x16 spatial chunk"),
                    ni: 0,
                    axis: 0,
                    reservoir: ReservoirEnd::B,
                    nc: u32::try_from(chunk).expect("chunk count fits u32"),
                    a,
                    b: VACUUM,
                    capacity_a: ga.capacity,
                    capacity_b: gb.capacity,
                    stiff,
                    period: 1,
                });
            }
        }
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss
        )]
        let substeps = {
            let n = (dt * self.faces * stiffness).ceil();
            if n.is_finite() && n >= 1.0 {
                (n.min(self.config.max_substeps as f32) as u32).max(1)
            } else {
                1
            }
        };
        // Multi-rate: the sub-step grid is a power of two, and an edge needing fewer sub-steps than the grid has is computed on a
        // coarser cadence (every `period` sub-steps over that much time), so one stiff edge no longer makes every edge pay for it.
        // Each edge still moves the same flux out of one cell and into the other, so conservation is unchanged.
        if let Some(worst) = live_edges
            .iter()
            .flatten()
            .max_by(|x, y| x.stiff.total_cmp(&y.stiff))
        {
            self.stats.stiffest_cell = worst.a;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            {
                self.stats.stiffest_milli = (worst.stiff * 1000.0).min(4.0e9) as u32;
            }
        }
        self.stats.slow_edges = 0;
        self.stats.edges =
            u32::try_from(live_edges.iter().map(Vec::len).sum::<usize>()).unwrap_or(u32::MAX);
        let substeps = if self.multirate && substeps > 1 {
            let grid = substeps
                .next_power_of_two()
                .min(prev_power_of_two(self.config.max_substeps.max(1)));
            #[allow(
                clippy::cast_precision_loss,
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss
            )]
            let wanted = |stiff: f32| -> u32 {
                let n = (dt * self.faces * stiff).ceil();
                if n.is_finite() && n >= 1.0 {
                    (n.min(grid as f32) as u32).next_power_of_two().min(grid)
                } else {
                    1
                }
            };
            live_edges.par_iter_mut().for_each(|edges| {
                for e in edges {
                    e.period = grid / wanted(e.stiff);
                }
            });
            let slow = live_edges.iter().flatten().filter(|e| e.period > 1).count();
            self.stats.slow_edges = u32::try_from(slow).unwrap_or(u32::MAX);
            grid
        } else {
            substeps
        };
        self.stats.substeps = substeps;
        // The substeps one step needs on its own: how far the stride may grow before the cap (the monotone bound) is hit.
        let base_substeps = {
            let n = (self.config.dt * self.faces * stiffness).ceil();
            if n.is_finite() && n >= 1.0 { n } else { 1.0 }
        };
        #[allow(clippy::cast_precision_loss)]
        let sub_dt = dt / substeps as f32;

        let start = cells.snapshot();
        if K::IMPLICIT_BULK {
            self.implicit_bulk(cells, &live_edges, dt);
        }
        // The same crossing faces are used by every diffusion substep. Look
        // them up once from the live edges rather than probing three reverse
        // neighbours and geometry for every target cell on every substep.
        // Sort by receiving cell then axis to preserve floating point order.
        let mut crossings = vec![Vec::new(); targets.len()];
        for (from, (&chunk, edges)) in owners.iter().zip(&live_edges).enumerate() {
            for e in edges {
                let target = e.nc as usize;
                if target != chunk && !e.gb().reservoir {
                    let recv = targets.binary_search(&target).expect("live edge target");
                    crossings[recv].push((e.ni, e.axis, e.i, from));
                }
            }
        }
        for list in &mut crossings {
            list.sort_unstable();
        }
        let mut next = vec![false; chunks];
        self.times.setup += take(&mut lap);
        for s in 0..substeps {
            let last = s + 1 == substeps;
            // Every flux is computed from the substep's start before any
            // cell is written, so they read `cells` directly: a snapshot
            // here would make each substep copy every target chunk.
            let fluxes: Vec<ChunkFlux<K::Flux>> = {
                let this = &*self;
                let old = &*cells;
                owners
                    .par_iter()
                    .zip(live_edges.par_iter())
                    .map(|(&c, edges)| this.chunk_flux(c, edges, old, sub_dt, s, last))
                    .collect()
            };
            self.times.flux += take(&mut lap);
            let mut live = 0u32;
            for f in &fluxes {
                live = live.saturating_add(f.live);
                for (l, v) in self.ledger.iter_mut().zip(&f.ledger) {
                    *l += v;
                }
                for &(slot, amount) in &f.extra {
                    if let Some(value) = self.ledger.get_mut(slot) {
                        *value += amount;
                    }
                }
                for &w in &f.wake {
                    next[w] = true;
                }
            }
            self.stats.live_edges = live;
            // The chunks this sub-step writes at all: an owner with a summed flux, and the neighbour a strip crosses into. Writing
            // visits every cell of a chunk and its six neighbours, so a chunk with nothing to take is not visited (at idle most
            // sub-steps only move the few edges on their turn).
            let mut dirty = vec![false; chunks];
            for &c in &port_targets {
                dirty[c] = true;
            }
            for (&c, f) in owners.iter().zip(&fluxes) {
                let (own, east, north, up) = (
                    !f.net.sum.is_empty(),
                    !f.east.sum.is_empty(),
                    !f.north.sum.is_empty(),
                    !f.up.sum.is_empty(),
                );
                if own {
                    dirty[c] = true;
                }
                if east || north || up {
                    let nbs = self.chunk_neighbors(c, geom.grid);
                    for (face, nb) in Face::ALL.iter().zip(nbs) {
                        let crosses = match face {
                            Face::East => east,
                            Face::North => north,
                            Face::Up => up,
                            _ => false,
                        };
                        if let (true, Some(nb)) = (crosses, nb) {
                            dirty[nb] = true;
                        }
                    }
                    if up {
                        for (face, nb) in self.shifted_vertical_chunks(c, geom.grid) {
                            if face == Face::Up {
                                dirty[nb] = true;
                            }
                        }
                    }
                }
            }
            // Only a chunk with something to take is listed: listing densifies (a uniform chunk would be expanded and copied).
            let written: Vec<usize> = targets.iter().copied().filter(|&c| dirty[c]).collect();
            cells.par_for_listed_chunks_mut(&written, |chunk, values| {
                let own = fluxes.get(slot[chunk] as usize);
                let incoming = &crossings[targets.binary_search(&chunk).expect("write target")];
                let mut incoming = incoming.iter().peekable();
                for (i, value) in values.iter_mut().enumerate() {
                    let mut net = own.and_then(|f| f.net.get(i));
                    while incoming.peek().is_some_and(|&&(at, ..)| usize::from(at) == i) {
                        let &(_, axis, source, from) = incoming.next().expect("peeked edge");
                        if let Some(f) = fluxes[from].crossing(usize::from(axis), usize::from(source)) {
                            net = Some(match net {
                                Some(n) => n + f,
                                None => f,
                            });
                        }
                    }
                    if let Some(net) = net {
                        K::apply_flux(value, net);
                    }
                }
            });
        }

        self.times.apply += take(&mut lap);
        // A chunk the whole step left unchanged up to rounding has reached
        // the scheme's fixed point in f32 and sleeps (see `FieldKind::quiet`).
        for &c in &targets {
            if next[c] && !self.active_changed(c, cells, &start) {
                next[c] = false;
            }
        }

        self.times.quiet += take(&mut lap);
        // Local physics and cached intensive values on every touched chunk.
        let awake: Vec<AtomicBool> = (0..chunks).map(|_| AtomicBool::new(false)).collect();
        let layout = self.layout;
        let active = &self.active;
        // A chunk that is neither awake nor written since the step began has nothing to run or refresh, and stays as it is (a
        // uniform neighbour of an active chunk is not expanded every step).
        let touched: Vec<usize> = targets
            .iter()
            .copied()
            .filter(|&c| active[c] || cells.chunk_differs(&start, c))
            .collect();
        let losses = std::sync::Mutex::new(Vec::new());
        cells.par_for_listed_chunks_mut(&touched, |chunk, values| {
            let mut discarded = Vec::new();
            for (i, value) in values.iter_mut().enumerate() {
                let Some(index) = layout.index_of(chunk, i) else {
                    continue;
                };
                let g = geom.store.get(index).unwrap_or_default();
                if !g.is_node() {
                    continue;
                }
                if g.reservoir {
                    if active[chunk] && K::relax(value, g.capacity, dt) {
                        awake[chunk].store(true, Ordering::Relaxed);
                    }
                    continue;
                }
                if let Some(flux) = K::prune(value) {
                    discarded.push(flux);
                }
                if active[chunk] && K::local(value, g.capacity, dt) {
                    awake[chunk].store(true, Ordering::Relaxed);
                }
                K::refresh(value, g.capacity);
                if K::pending_event(value) {
                    awake[chunk].store(true, Ordering::Relaxed);
                }
            }
            if !discarded.is_empty() {
                losses
                    .lock()
                    .expect("loss reduction")
                    .push((chunk, discarded));
            }
        });
        // Deterministic across Rayon pool sizes. Only chunks losing traces
        // enter the reduction or allocate a list.
        let mut losses = losses.into_inner().expect("loss reduction");
        losses.sort_unstable_by_key(|(chunk, _)| *chunk);
        for (_, discarded) in losses {
            for flux in discarded {
                K::flux_totals(&flux, &mut self.trace_losses);
                K::flux_totals(&flux, &mut self.ledger);
            }
        }
        self.times.local += take(&mut lap);
        self.stats.kept_edges =
            u32::try_from(next.iter().filter(|&&n| n).count()).unwrap_or(u32::MAX);
        let mut kept_local = 0u32;
        for (n, a) in next.iter_mut().zip(&awake) {
            if a.load(Ordering::Relaxed) {
                kept_local += 1;
                *n = true;
            }
        }
        self.stats.kept_local = kept_local;
        if self.stride_cap > 1 {
            #[allow(clippy::cast_precision_loss)]
            let rate = if woke || kept_local > 0 {
                f32::INFINITY
            } else {
                self.max_relative_change(cells, &start, &targets) / steps.max(1) as f32
            };
            let by_rate = if rate > 0.0 {
                (K::STRIDE_TOLERANCE / rate).floor()
            } else {
                f32::INFINITY
            };
            #[allow(
                clippy::cast_precision_loss,
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss
            )]
            let wanted = {
                let by_cap = (self.config.max_substeps as f32 / base_substeps).floor();
                by_rate.min(by_cap).min(self.stride_cap as f32).max(1.0) as u32
            };
            self.set_stride(wanted, rate);
        }
        // A chunk that goes (or stays) to sleep and holds one exact value in every cell is stored once: vacuum-like regions and
        // settled rooms cost one value, not a chunk of cells. Values are unchanged; a later write expands it again.
        let sleepers: Vec<usize> = touched.iter().copied().filter(|&c| !next[c]).collect();
        let released = cells.compact_chunks(&sleepers);
        self.stats.compacted_chunks = u32::try_from(released).unwrap_or(u32::MAX);
        self.active = next;
    }

    /// Implicit bulk flow over this advance's live edges ([`FieldKind::IMPLICIT_BULK`]). Backward Euler on the potential: each cell's
    /// end potential satisfies `p' = p + c dt G sum(p_nb' - p')`, solved by Gauss-Seidel sweeps in a fixed order (deterministic for
    /// any thread count) until no potential moves by more than [`IMPLICIT_TOLERANCE`] of its size. Each edge then moves
    /// `dt G (p_a' - p_b')` from `a` to `b` in the giver's proportions, the same amount out of one cell and into the other, so the
    /// totals are unchanged; what a reservoir receives goes to the ledger. Being implicit it never overshoots (no ringing) and levels a
    /// large gap in one advance instead of one cell per sub-step, so the explicit sub-steps are sized for the rest of the physics alone.
    #[allow(clippy::cast_possible_truncation)]
    fn implicit_bulk(
        &mut self,
        cells: &mut CowStore<K::Value>,
        live_edges: &[Vec<LiveEdge>],
        dt: f32,
    ) {
        let edge_count = live_edges.iter().map(Vec::len).sum::<usize>();
        if edge_count == 0 || dt <= 0.0 {
            return;
        }
        // Keep the synthetic reservoir outside the real cell index span.
        // Otherwise a single vent forces the entire station onto sparse sorting.
        let all = live_edges.iter().flatten();
        let vacuum = K::VENTS_TO_SPACE && all.clone().any(|e| e.b == VACUUM);
        let index = BulkIndex::new(
            all.map(|e| (e.a, if e.b == VACUUM { e.a } else { e.b })),
            edge_count,
        );
        let n = index.ids.len() + usize::from(vacuum);
        let mut geoms = vec![Geom::default(); n];
        let mut edges = Vec::with_capacity(edge_count);
        let mut offsets = vec![0usize; n + 1];
        for e in live_edges.iter().flatten() {
            let a = index.position(e.a);
            let b = if e.b == VACUUM {
                (n - 1) as u32
            } else {
                index.position(e.b)
            };
            geoms[a as usize] = e.ga();
            geoms[b as usize] = e.gb();
            offsets[a as usize + 1] += 1;
            offsets[b as usize + 1] += 1;
            edges.push((a, b, 0.0f32));
        }
        let BulkIndex {
            mut ids, positions, ..
        } = index;
        if vacuum {
            ids.push(VACUUM);
        }
        drop(positions);
        let (mut p0, mut slope) = (vec![0.0f32; n], vec![0.0f32; n]);
        let reservoirs: Vec<bool> = geoms.iter().map(|g| g.reservoir).collect();
        for i in 1..=n {
            offsets[i] += offsets[i - 1];
        }
        let mut adj = vec![(0u32, 0.0f32); offsets[n]];
        let mut given = vec![0.0f32; n];
        let mut remaining = f64::from(dt);
        while remaining > 0.0 {
            for (k, (&c, &g)) in ids.iter().zip(&geoms).enumerate() {
                let (p, s) = if c == VACUUM {
                    (0.0, 0.0)
                } else {
                    cells
                        .with(c, |v| K::bulk_potential(side(v, g, self.faces)))
                        .unwrap_or((0.0, 0.0))
                };
                p0[k] = p;
                slope[k] = if g.reservoir { 0.0 } else { s.max(0.0) };
            }
            // Re-evaluate the interval as the pressure equalizes. Geometry,
            // index and solver buffers stay valid for the whole worker frame.
            let hz = edges
                .iter()
                .map(|&(a, b, _)| K::bulk_hz((p0[a as usize] - p0[b as usize]).abs()))
                .max()
                .unwrap_or(0);
            let first = remaining == f64::from(dt);
            let full_dt = dt;
            self.stats.peak_bulk_hz = self.stats.peak_bulk_hz.max(hz);
            self.stats.bulk_steps += 1;
            let interval = if hz == 0 {
                remaining
            } else {
                remaining.min(1.0 / f64::from(hz))
            };
            remaining -= interval;
            if remaining < 1.0e-8 {
                remaining = 0.0;
            }
            let dt = interval as f32;
            // Use row starts as write cursors. On completion each is the next
            // row's start. Restore them without allocating a second cursor table.
            for (a, b, g) in &mut edges {
                let (a, b) = (*a, *b);
                *g = K::bulk_conductance(p0[a as usize] - p0[b as usize]) * dt;
                for (i, j) in [(a as usize, b), (b as usize, a)] {
                    adj[offsets[i]] = (j, *g);
                    offsets[i] += 1;
                }
            }
            offsets.copy_within(..n, 1);
            offsets[0] = 0;
            // A breach should only accelerate its connected pressure network.
            // Fixed reservoirs (including a shared vacuum) do not couple rooms.
            // Split only when the full worker step would require multiple solves.
            if first && hz > 0 && remaining > 0.0 && edge_count > 256 {
                let mut hot = vec![false; n];
                let mut frontier = Vec::new();
                for &(a, b, _) in &edges {
                    let (a, b) = (a as usize, b as usize);
                    if K::bulk_hz((p0[a] - p0[b]).abs()) > 0 {
                        for i in [a, b] {
                            if !reservoirs[i] && !hot[i] {
                                hot[i] = true;
                                frontier.push(i);
                            }
                        }
                    }
                }
                while let Some(i) = frontier.pop() {
                    for &(j, _) in &adj[offsets[i]..offsets[i + 1]] {
                        let j = j as usize;
                        if !reservoirs[j] && !hot[j] {
                            hot[j] = true;
                            frontier.push(j);
                        }
                    }
                }
                let heated = |a: u32, b: u32| hot[a as usize] || hot[b as usize];
                if edges.iter().any(|&(a, b, _)| !heated(a, b)) {
                    let mut islands = [Vec::new(), Vec::new()];
                    for (&e, &(a, b, _)) in live_edges.iter().flatten().zip(&edges) {
                        islands[usize::from(heated(a, b))].push(e);
                    }
                    drop((
                        adj, offsets, slope, p0, geoms, edges, ids, reservoirs, given, hot,
                    ));
                    self.stats.bulk_steps -= 1;
                    for group in &islands {
                        self.implicit_bulk(cells, std::slice::from_ref(group), full_dt);
                    }
                    return;
                }
            }
            let mut p = p0.clone();
            self.stats.implicit_sweeps += BulkSystem {
                initial: &p0,
                slope: &slope,
                offsets: &offsets,
                adj: &adj,
            }
            .solve(&mut p);

            // What each edge moves, and each giver's total: a cell never gives more than it holds (its edges' moves are scaled down
            // together when they would), so every move is real and the totals stay exact.
            given.fill(0.0);
            for (a, b, g) in &mut edges {
                let (a, b) = (*a as usize, *b as usize);
                let m = *g * (p[a] - p[b]);
                *g = m;
                if m > 0.0 {
                    given[a] += m;
                } else {
                    given[b] -= m;
                }
            }
            drop(p);
            let held: Vec<f32> = ids
                .iter()
                .enumerate()
                .map(|(k, &c)| {
                    if reservoirs[k] {
                        f32::INFINITY
                    } else {
                        cells.with(c, K::bulk_held).unwrap_or(0.0)
                    }
                })
                .collect();
            // A gas flux contains all species. Allocate one page only where
            // material actually flows and release it as its cells are written.
            const PAGE: usize = 256;
            let mut net: Vec<Option<Vec<K::Flux>>> = vec![None; n.div_ceil(PAGE)];
            for (e, &(a, b, m)) in live_edges.iter().flatten().zip(&edges) {
                let (a, b) = (a as usize, b as usize);
                let giver = if m > 0.0 { a } else { b };
                let scale = if given[giver] > held[giver] && given[giver] > 0.0 {
                    held[giver] / given[giver]
                } else {
                    1.0
                };
                let amount = m * scale;
                if amount == 0.0 || !amount.is_finite() {
                    continue;
                }
                let flux = cells
                    .with(e.a, |va| {
                        let transfer = |vb: &K::Value| {
                            K::bulk_move(
                                side(va, e.ga(), self.faces),
                                side(vb, e.gb(), self.faces),
                                amount,
                            )
                        };
                        if e.b == VACUUM {
                            Some(transfer(&K::Value::default()))
                        } else {
                            cells.with(e.b, transfer)
                        }
                    })
                    .flatten()
                    .unwrap_or_default();
                for (index, delta) in [(a, -flux.clone()), (b, flux.clone())] {
                    if !reservoirs[index] {
                        let page =
                            net[index / PAGE].get_or_insert_with(|| vec![K::Flux::default(); PAGE]);
                        page[index % PAGE] = std::mem::take(&mut page[index % PAGE]) + delta;
                    }
                }
                if e.gb().reservoir {
                    K::flux_totals(&flux, &mut self.ledger);
                } else if e.ga().reservoir {
                    K::flux_totals(&-flux, &mut self.ledger);
                }
            }
            drop(held);
            for (block, (cells_in_page, page)) in ids.chunks(PAGE).zip(net).enumerate() {
                for (i, &c) in cells_in_page.iter().enumerate() {
                    if reservoirs[block * PAGE + i] {
                        continue;
                    }
                    if let Some(mut v) = cells.get(c) {
                        // Preserve apply_flux(default) even on untouched cells.
                        K::apply_flux(
                            &mut v,
                            page.as_ref().map(|p| p[i].clone()).unwrap_or_default(),
                        );
                        cells.set(c, v);
                    }
                }
            }
        }
    }

    /// The largest [`FieldKind::relative_change`] of any cell of the listed chunks between `start` and `cells`.
    fn max_relative_change(
        &self,
        cells: &CowStore<K::Value>,
        start: &CowStore<K::Value>,
        targets: &[usize],
    ) -> f32 {
        targets
            .par_iter()
            .map(|&c| match (cells.chunk(c), start.chunk(c)) {
                (Some(now), Some(then)) if !now.same_alloc(&then) => now
                    .iter()
                    .zip(then.iter())
                    .map(|(a, b)| K::relative_change(b, a))
                    .fold(
                        0.0f32,
                        |m, v| if v.is_nan() { f32::INFINITY } else { m.max(v) },
                    ),
                (Some(_) | None, Some(_) | None)
                    if cells.chunk(c).is_none() == start.chunk(c).is_none() =>
                {
                    0.0
                }
                _ => f32::INFINITY,
            })
            .reduce(|| 0.0, f32::max)
    }

    /// Sets the stride, recording the change (the first few are logged to stderr: a stride that flaps shows up there and in the gauges).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn set_stride(&mut self, stride: u32, rate: f32) {
        static LOGGED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let stride = stride.max(1);
        self.stats.rate_ppm = if rate.is_finite() {
            (rate * 1.0e6).min(4.0e9) as u32
        } else {
            u32::MAX
        };
        if stride != self.stride {
            self.stats.stride_changes += 1;
            if LOGGED.fetch_add(1, Ordering::Relaxed) < 64 {
                eprintln!(
                    "verdigris field {}: stride {} -> {} (rate {rate:.3e}/step, tolerance {:.1e}, step {}, skipped {})",
                    K::NAME,
                    self.stride,
                    stride,
                    K::STRIDE_TOLERANCE,
                    self.stats.steps,
                    self.stats.skipped_steps
                );
            }
            self.stride = stride;
        }
        self.stats.stride = stride;
    }

    fn active_changed(
        &self,
        chunk: usize,
        cells: &CowStore<K::Value>,
        start: &CowStore<K::Value>,
    ) -> bool {
        match (cells.chunk(chunk), start.chunk(chunk)) {
            (Some(now), Some(then)) => {
                !now.same_alloc(&then) && now.iter().zip(then.iter()).any(|(a, b)| !K::quiet(b, a))
            }
            (None, None) => false,
            _ => true,
        }
    }

    /// Calls `f(a, b, face_axis, a_index, b_index)` for each existing edge
    /// on the positive faces of `chunk` whose two ends are field nodes, not
    /// both reservoirs, and where either end's chunk is active.
    fn for_live_edges(
        &self,
        chunk: usize,
        geom: &Geo<'_>,
        mut f: impl FnMut(usize, usize, u32, Geom, u32, Geom, usize, usize),
    ) {
        let Some(local) = geom.store.chunk(chunk) else {
            return;
        };
        for (i, &ga) in local.iter().enumerate() {
            if !ga.is_node() {
                continue;
            }
            let Some(index) = self.layout.index_of(chunk, i) else {
                continue;
            };
            let blocked = geom.blocked(index, &ga);
            let rotated = geom.grid.filter(|g| g.has_rotated_links());
            for (axis, (plus, minus)) in AXES.iter().enumerate() {
                if blocked.contains(*plus) {
                    continue;
                }
                let Some((nb, back)) = geom.link(self.dims, index, *plus) else {
                    continue;
                };
                // A rotated pair is owned by one canonical side, which may
                // meet it on any face; it is visited below or here.
                let axis = if back == *minus {
                    axis
                } else if Grid::owns_rotated(index, *plus, nb, back) {
                    ROTATED_AXIS + *plus as usize
                } else {
                    continue;
                };
                let Some((nc, ni)) = self.layout.locate(nb) else {
                    continue;
                };
                if !(self.active[chunk] || self.active[nc]) {
                    continue;
                }
                let gb = if nc == chunk {
                    *local.get(ni)
                } else {
                    geom.store.get(nb).unwrap_or_default()
                };
                if !gb.is_node()
                    || (ga.reservoir && gb.reservoir)
                    || geom.blocked(nb, &gb).contains(back)
                {
                    continue;
                }
                f(i, axis, index, ga, nb, gb, nc, ni);
            }
            // The negative planar faces own only the rotated pairs they
            // sort first in (an aligned pair is owned by its positive side).
            let Some(grid) = rotated else {
                continue;
            };
            for face in [Face::West, Face::South] {
                if blocked.contains(face) {
                    continue;
                }
                let Some((nb, back)) = grid.rotated_link(index, face) else {
                    continue;
                };
                if !Grid::owns_rotated(index, face, nb, back) {
                    continue;
                }
                let Some((nc, ni)) = self.layout.locate(nb) else {
                    continue;
                };
                if !(self.active[chunk] || self.active[nc]) {
                    continue;
                }
                let gb = if nc == chunk {
                    *local.get(ni)
                } else {
                    geom.store.get(nb).unwrap_or_default()
                };
                if !gb.is_node()
                    || (ga.reservoir && gb.reservoir)
                    || geom.blocked(nb, &gb).contains(back)
                {
                    continue;
                }
                f(i, ROTATED_AXIS + face as usize, index, ga, nb, gb, nc, ni);
            }
        }
    }

    /// The largest stiffness of the chunk's live edges, with the edges themselves: which edges are live depends on the geometry, the
    /// active set and the grid, none of which change during a step, so the sub-steps reuse this list instead of scanning every
    /// cell of the chunk again (16 scans of 4096 cells per chunk per step at idle).
    fn chunk_stiffness(
        &self,
        chunk: usize,
        cells: &CowStore<K::Value>,
        geom: &Geo<'_>,
    ) -> (f32, Vec<LiveEdge>) {
        let mut max = 0.0f32;
        let mut edges = Vec::new();
        let local = cells.chunk(chunk);
        self.for_live_edges(chunk, geom, |i, axis, a, ga, b, gb, nc, ni| {
            let stiffness = |va: &K::Value, vb: &K::Value| {
                K::stiffness(side(va, ga, self.faces), side(vb, gb, self.faces))
            };
            let s = match local {
                Some(view) if nc == chunk => stiffness(view.get(i), view.get(ni)),
                _ => cells
                    .with(a, |va| cells.with(b, |vb| stiffness(va, vb)))
                    .flatten()
                    .unwrap_or(0.0),
            };
            let s = if s.is_finite() { s.max(0.0) } else { 0.0 };
            max = max.max(s);
            edges.push(LiveEdge {
                i: u8::try_from(i).expect("16x16 spatial chunk"),
                ni: u8::try_from(ni).expect("16x16 spatial chunk"),
                nc: u32::try_from(nc).expect("chunk count fits u32"),
                axis: u8::try_from(axis).expect("three axes"),
                a,
                b,
                capacity_a: ga.capacity,
                capacity_b: gb.capacity,
                reservoir: if ga.reservoir {
                    ReservoirEnd::A
                } else if gb.reservoir {
                    ReservoirEnd::B
                } else {
                    ReservoirEnd::Neither
                },
                stiff: s,
                period: 1,
            });
        });
        (max, edges)
    }

    fn chunk_flux(
        &self,
        chunk: usize,
        edges: &[LiveEdge],
        old: &CowStore<K::Value>,
        dt: f32,
        step: u32,
        last: bool,
    ) -> ChunkFlux<K::Flux> {
        let len = self.layout.chunk_len();
        let edge = CHUNK_EDGE as usize;
        let mut out = ChunkFlux {
            net: Strip::new(),
            east: Strip::new(),
            north: Strip::new(),
            up: Strip::new(),
            remote: Vec::new(),
            ledger: vec![0.0; K::QUANTITIES],
            extra: Vec::new(),
            wake: Vec::new(),
            live: 0,
        };
        let local = old.chunk(chunk);
        for e in edges {
            let LiveEdge {
                i,
                axis,
                a,
                b,
                period,
                nc,
                ni,
                ..
            } = *e;
            let (ga, gb) = (e.ga(), e.gb());
            let (i, nc) = (usize::from(i), nc as usize);
            let due = step % period == 0;
            // An edge into a sleeping chunk only flows once it is unsettled,
            // so a sleeping chunk is never written until it wakes.
            let boundary = self.active[chunk] != self.active[nc];
            if !due && !(last || boundary) {
                // A slow edge between its turns, nothing to judge: no reads at all (the point of the cadence).
                continue;
            }
            let evaluate = |va: &K::Value, vb: &K::Value| {
                let (sa, sb) = (side(va, ga, self.faces), side(vb, gb, self.faces));
                let settled = (last || boundary) && K::settled(sa, sb);
                let flux = if due {
                    K::flux(sa, sb, dt * period as f32)
                } else {
                    Default::default()
                };
                (flux, settled || !(last || boundary))
            };
            // Most edges are interior. The cached chunk view covers dense and
            // uniform storage; with() still supplies implicit default cells.
            let (flux, settled) = match local {
                _ if b == VACUUM => old
                    .with(a, |va| evaluate(va, &K::Value::default()))
                    .unwrap_or_default(),
                Some(view) if nc == chunk => evaluate(view.get(i), view.get(usize::from(ni))),
                _ => {
                    let Some(pair) = old
                        .with(a, |va| old.with(b, |vb| evaluate(va, vb)))
                        .flatten()
                    else {
                        continue;
                    };
                    pair
                }
            };
            if boundary && settled {
                continue;
            }
            if !due {
                // A slow edge between its turns: only its settled test counts (it keeps its chunks awake).
                if !settled {
                    for c in [chunk, nc] {
                        if !out.wake.contains(&c) {
                            out.wake.push(c);
                        }
                    }
                }
                continue;
            }
            if gb.reservoir {
                K::flux_totals(&flux, &mut out.ledger);
                K::extra_totals(&flux, &mut out.extra);
            } else if ga.reservoir {
                let reverse = -flux.clone();
                K::flux_totals(&reverse, &mut out.ledger);
                K::extra_totals(&reverse, &mut out.extra);
            }
            // `a` (here) gives the flux up, `b` receives it.
            if !ga.reservoir {
                out.net.add(len, i, -flux.clone());
            }
            if gb.reservoir {
                // The ledger receives this outflow. Reservoir state is fixed.
            } else if nc == chunk {
                out.net.add(len, usize::from(ni), flux);
            } else if ChunkFlux::<K::Flux>::interior_crossing(usize::from(axis), i) {
                out.remote.push((usize::from(axis), i, flux));
            } else {
                match axis {
                    0 => out.east.add(edge, i / edge, flux),
                    1 => out.north.add(edge, i % edge, flux),
                    _ => out.up.add(len, i, flux),
                }
            }
            out.live += 1;
            if !settled {
                for c in [chunk, nc] {
                    if !out.wake.contains(&c) {
                        out.wake.push(c);
                    }
                }
            }
        }
        out
    }
}

/// Rows are ordered by cell id. A disconnected deck or a strip of rooms can
/// advance independently when no edge crosses the cut in this ordering.
/// Interleaved islands stay together to avoid permuting the solver or fluxes.
struct BulkSystem<'a> {
    initial: &'a [f32],
    slope: &'a [f32],
    offsets: &'a [usize],
    adj: &'a [(u32, f32)],
}

impl BulkSystem<'_> {
    /// One Gauss-Seidel sweep in ascending order inside a closed region.
    fn sweep(&self, base: usize, p: &mut [f32]) -> f32 {
        let mut moved = 0.0f32;
        for i in 0..p.len() {
            let k = base + i;
            let c = self.slope[k];
            let row = &self.adj[self.offsets[k]..self.offsets[k + 1]];
            if c <= 0.0 || row.is_empty() {
                continue;
            }
            let (sum, weight) = row.iter().fold((0.0f32, 0.0f32), |(s, w), &(j, g)| {
                (s + g * p[j as usize - base], w + g)
            });
            let next = (self.initial[k] + c * sum) / (1.0 + c * weight);
            moved = moved.max((next - p[i]).abs() / p[i].abs().max(1.0));
            p[i] = next;
        }
        moved
    }

    /// Every live edge is stored in both directions. If the largest endpoint
    /// in the prefix is inside it, the suffix cannot refer back to that prefix.
    /// Include fixed reservoirs in the scan even though sweep skips their rows.
    fn regions<'p>(&self, mut p: &'p mut [f32]) -> Vec<(usize, &'p mut [f32])> {
        const MIN_ROWS: usize = 2048;
        let mut regions = Vec::new();
        let mut base = 0;
        if p.len() >= 2 * MIN_ROWS && rayon::current_num_threads() > 1 {
            let mut reach = 0;
            for end in 1..=p.len() - MIN_ROWS {
                for &(j, _) in &self.adj[self.offsets[end - 1]..self.offsets[end]] {
                    reach = reach.max(j as usize);
                }
                if reach < end && end - base >= MIN_ROWS {
                    let (head, rest) = p.split_at_mut(end - base);
                    regions.push((base, head));
                    p = rest;
                    base = end;
                }
            }
        }
        if base != 0 {
            regions.push((base, p));
        }
        regions
    }

    fn solve(&self, p: &mut [f32]) -> u32 {
        // Settled atmospheres need only one sweep. Avoid partitioning them.
        if self.sweep(0, p) < IMPLICIT_TOLERANCE {
            return 1;
        }
        let mut regions = self.regions(p);
        if regions.is_empty() {
            drop(regions);
            return (2..=IMPLICIT_SWEEPS)
                .find(|_| self.sweep(0, p) < IMPLICIT_TOLERANCE)
                .unwrap_or(IMPLICIT_SWEEPS);
        }
        for step in 2..=IMPLICIT_SWEEPS {
            // Keep one global convergence barrier. Stopping each island early
            // would change rounding and the amounts transferred by later edges.
            let moved = regions
                .par_iter_mut()
                .map(|(base, rows)| self.sweep(*base, rows))
                .reduce(|| 0.0, f32::max);
            if moved < IMPLICIT_TOLERANCE {
                return step;
            }
        }
        IMPLICIT_SWEEPS
    }
}

/// Ascending solver rows. Dense rooms need just one indexed lookup per
/// endpoint. Distant islands use a sorted vector instead of allocating the
/// intervening part of the world.
struct BulkIndex {
    ids: Vec<u32>,
    base: u32,
    positions: Vec<u32>,
}

impl BulkIndex {
    fn new(edges: impl Iterator<Item = (u32, u32)> + Clone, count: usize) -> Self {
        let endpoints = edges.flat_map(|(a, b)| [a, b]);
        let (base, last) = endpoints
            .clone()
            .fold((u32::MAX, 0), |(lo, hi), c| (lo.min(c), hi.max(c)));
        let span = last.checked_sub(base).and_then(|d| d.checked_add(1));
        if let Some(len) = span.filter(|&n| n as usize <= count.saturating_mul(4)) {
            let mut positions = vec![0; len as usize];
            let mut unique = 0;
            for c in endpoints {
                let row = &mut positions[(c - base) as usize];
                if *row == 0 {
                    *row = 1;
                    unique += 1;
                }
            }
            let mut ids = Vec::with_capacity(unique);
            for (i, row) in positions.iter_mut().enumerate() {
                if *row != 0 {
                    *row = u32::try_from(ids.len()).expect("cell index fits u32");
                    ids.push(base + u32::try_from(i).expect("span fits u32"));
                }
            }
            Self {
                ids,
                base,
                positions,
            }
        } else {
            let mut ids = Vec::with_capacity(count.saturating_mul(2));
            ids.extend(endpoints);
            ids.sort_unstable();
            ids.dedup();
            ids.shrink_to_fit();
            Self {
                ids,
                base,
                positions: Vec::new(),
            }
        }
    }

    fn position(&self, c: u32) -> u32 {
        if self.positions.is_empty() {
            u32::try_from(self.ids.binary_search(&c).expect("edge endpoint"))
                .expect("cell index fits u32")
        } else {
            self.positions[(c - self.base) as usize]
        }
    }
}

/// Both ends cannot be reservoirs: such an edge is never live.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ReservoirEnd {
    Neither,
    A,
    B,
}

// Grid lengths fit u32. No valid cell index can equal this fixed zero-potential reservoir.
const VACUUM: u32 = u32::MAX;

/// Face blocking has already been checked. Store only what side() consumes
/// and cache the neighbour's spatial chunk and slot for every substep.
#[derive(Clone, Copy)]
struct LiveEdge {
    i: u8,
    ni: u8,
    axis: u8,
    reservoir: ReservoirEnd,
    nc: u32,
    a: u32,
    b: u32,
    capacity_a: f32,
    capacity_b: f32,
    /// The edge's own stiffness (1/s).
    stiff: f32,
    /// The edge is computed every period-th sub-step.
    period: u32,
}

impl LiveEdge {
    fn ga(&self) -> Geom {
        Geom {
            reservoir: self.reservoir == ReservoirEnd::A,
            ..Geom::cell(self.capacity_a)
        }
    }

    fn gb(&self) -> Geom {
        Geom {
            reservoir: self.reservoir == ReservoirEnd::B,
            ..Geom::cell(self.capacity_b)
        }
    }
}

/// A step's view of the geometry: the per-cell store plus the grid's
/// block layer.
struct Geo<'a> {
    store: &'a CowStore<Geom>,
    grid: Option<&'a Grid>,
    kind: BlockKind,
}

impl Geo<'_> {
    fn blocked(&self, index: u32, g: &Geom) -> Dir {
        match self.grid {
            Some(grid) => g.blocked.union(grid.blocked(self.kind, index)),
            None => g.blocked,
        }
    }

    /// The neighbour across `face` in `dims` and the neighbour's face that
    /// meets it, following the grid's z-links and connections
    /// (`Grid::link`) when one is registered, plain index arithmetic
    /// otherwise (a field with no grid, e.g. in a unit test).
    fn link(&self, dims: GridDims, index: u32, face: Face) -> Option<(u32, Face)> {
        match self.grid {
            Some(grid) => grid.link(index, face),
            None => dims.neighbor(index, face).map(|n| (n, face.opposite())),
        }
    }
}

fn side<V>(cell: &V, g: Geom, faces: f32) -> Side<'_, V> {
    Side {
        cell,
        capacity: g.capacity,
        inv_capacity: g.inv_capacity(),
        reservoir: g.reservoir,
        share: if g.reservoir {
            f32::INFINITY
        } else {
            1.0 / faces
        },
    }
}

/// The keys of a registered field.
pub struct FieldKey<K: FieldKind> {
    pub cells: DomainKey<K>,
    pub geometry: DomainKey<Geometry<K>>,
    pub state: Res<FieldState<K>>,
}

impl<K: FieldKind> Clone for FieldKey<K> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<K: FieldKind> Copy for FieldKey<K> {}
impl<K: FieldKind> fmt::Debug for FieldKey<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "FieldKey<{}>", K::NAME)
    }
}

/// Each field's counts after its last step, by field name: (active chunks, live edges, touched chunks). Written by the field's own frame task
/// as it steps (a few relaxed stores), read by a metrics reader (the MC Health panel) without walking or locking the world.
static FIELD_COUNTS: std::sync::RwLock<
    Vec<(
        &'static str,
        [std::sync::Arc<std::sync::atomic::AtomicU32>; 3],
    )>,
> = std::sync::RwLock::new(Vec::new());

fn publish_field_counts(name: &'static str, stats: &FieldStats) {
    use std::sync::atomic::Ordering;
    let values = [stats.active_chunks, stats.live_edges, stats.touched_chunks];
    if let Some((_, slots)) = FIELD_COUNTS
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .find(|(n, _)| *n == name)
    {
        for (slot, v) in slots.iter().zip(values) {
            slot.store(v, Ordering::Relaxed);
        }
        return;
    }
    let slots = values.map(|v| std::sync::Arc::new(std::sync::atomic::AtomicU32::new(v)));
    FIELD_COUNTS
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push((name, slots));
}

/// Every field's counts after its last step: (name, active chunks, live edges, touched chunks).
#[must_use]
pub fn field_counts() -> Vec<(&'static str, u32, u32, u32)> {
    use std::sync::atomic::Ordering;
    FIELD_COUNTS
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .map(|(n, s)| {
            (
                *n,
                s[0].load(Ordering::Relaxed),
                s[1].load(Ordering::Relaxed),
                s[2].load(Ordering::Relaxed),
            )
        })
        .collect()
}

/// Registers field `K` over `dims`: the geometry and cells domains (spatial
/// chunks), the field state, and its `field:<name>` frame task, reading its
/// blocked faces from `grid` (the world's grid resource; `None` for a field
/// that still carries them in [`Geom::blocked`]). Add the field before
/// tasks that should run after it in the frame.
pub fn add_field<K: FieldKind>(
    builder: &mut SimBuilder,
    dims: GridDims,
    config: FieldConfig,
    grid: Option<Res<Grid>>,
) -> FieldKey<K> {
    add_clocked_field::<K>(builder, dims, config, grid, None)
}

/// Fields registered on a world share the law step clock. Standalone
/// simulation tests can also use a fixed FieldConfig interval.
pub(crate) fn add_clocked_field<K: FieldKind>(
    builder: &mut SimBuilder,
    dims: GridDims,
    config: FieldConfig,
    grid: Option<Res<Grid>>,
    clock: Option<std::sync::Arc<crate::world::StepClock>>,
) -> FieldKey<K> {
    let layout = ChunkLayout::spatial(dims);
    let geometry = builder.add_domain::<Geometry<K>>(layout);
    let cells = builder.add_domain::<K>(layout);
    let state = builder.add_resource(
        format!("field:{}", K::NAME),
        FieldState::<K>::new(dims, config),
    );
    let (g, c) = (geometry.state(), cells.state());
    let profile = std::env::var_os("VG_FIELD_PROFILE").is_some();
    let mut task = Task::new(format!("field:{}", K::NAME), move |ctx| {
        let geom = ctx.read(g);
        let mut dom = ctx.write(c);
        let grid = grid.map(|r| ctx.read(r));
        let mut field = ctx.write(state);
        if let Some(clock) = &clock {
            #[allow(clippy::cast_possible_truncation)]
            { field.config.dt = clock.dt() as f32; }
        }
        let start = profile.then(std::time::Instant::now);
        field.step(&mut dom.store, &geom.store, grid.as_deref());
        if let Some(start) = start {
            let stats = field.stats();
            eprintln!("[field-step] name={} step={} skip={} elapsed_us={} chunks={} edges={} dt={} peak_hz={} solves={} sweeps={} diffusion={} stride={}",
                K::NAME, stats.steps, stats.skipped_steps, start.elapsed().as_micros(), stats.active_chunks,
                stats.edges, field.config.dt, stats.peak_bulk_hz, stats.bulk_steps, stats.implicit_sweeps, stats.substeps, stats.stride);
            let index = stats.steps + stats.skipped_steps;
            if index == 1 || index.is_multiple_of(60) {
                K::profile(&dom.store, &geom.store);
            }
        }
        publish_field_counts(K::NAME, &field.stats());
    })
    .reads(g.id())
    .writes(c.id())
    .writes(state.id());
    if let Some(r) = grid {
        task = task.reads(r.id());
    }
    builder.add_task(task);
    FieldKey {
        cells,
        geometry,
        state,
    }
}

/// The largest power of two not above `n` (`n >= 1`).
/// The most Gauss-Seidel sweeps of one implicit bulk solve, and the relative change of a potential under which it stops.
const IMPLICIT_SWEEPS: u32 = 64;
const IMPLICIT_TOLERANCE: f32 = 1.0e-5;

const fn prev_power_of_two(n: u32) -> u32 {
    1 << (31 - n.leading_zeros())
}

#[cfg(test)]
mod field_count_tests {
    use super::*;

    #[test]
    fn pressure_partitions_follow_edges_including_fixed_rows() {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(4)
            .build()
            .unwrap();
        pool.install(|| {
            let n = 8192;
            let mut p = vec![0.0; n];
            let mut offsets = vec![0; n + 1];
            let mut adj = Vec::new();
            for i in 0..n {
                if i % 2048 != 0 {
                    adj.push((u32::try_from(i - 1).unwrap(), 1.0));
                }
                if i % 2048 != 2047 {
                    adj.push((u32::try_from(i + 1).unwrap(), 1.0));
                }
                if i == 2050 || i == 4200 {
                    adj.push((6250 - u32::try_from(i).unwrap(), 1.0));
                }
                offsets[i + 1] = adj.len();
            }
            let system = BulkSystem {
                initial: &vec![1.0; n],
                slope: &vec![0.0; n],
                offsets: &offsets,
                adj: &adj,
            };
            let cuts: Vec<_> = system.regions(&mut p).iter().map(|r| r.0).collect();
            assert_eq!(cuts, [0, 2048, 6144]);
        });
    }

    #[test]
    #[ignore = "release pressure sweep benchmark, excludes matrix assembly and flux application"]
    fn bench_regional_pressure() {
        // Eight isolated 96x96 decks. Compare identical matrices, tolerances,
        // sweep counts and output pressures with only worker count changing.
        let side = 96;
        let n = side * side * 8;
        let mut offsets = vec![0; n + 1];
        let mut adj = Vec::new();
        let mut initial = vec![30.0; n];
        for k in 0..n {
            let x = k % side;
            let y = k / side % side;
            if x < side / 2 {
                initial[k] = 300.0;
            }
            for (open, j) in [
                (x > 0, k.wrapping_sub(1)),
                (x + 1 < side, k + 1),
                (y > 0, k.wrapping_sub(side)),
                (y + 1 < side, k + side),
            ] {
                if open {
                    adj.push((u32::try_from(j).unwrap(), 4.0));
                }
            }
            offsets[k + 1] = adj.len();
        }
        let system = BulkSystem {
            initial: &initial,
            slope: &vec![0.975; n],
            offsets: &offsets,
            adj: &adj,
        };
        let pools = [1, 4].map(|n| {
            rayon::ThreadPoolBuilder::new()
                .num_threads(n)
                .build()
                .unwrap()
        });
        let mut times = [Vec::new(), Vec::new()];
        let mut reference = None;
        for run in 0..8 {
            for i in [run % 2, 1 - run % 2] {
                let mut p = initial.clone();
                let start = std::time::Instant::now();
                let count = pools[i].install(|| system.solve(&mut p));
                let elapsed = start.elapsed();
                if run != 0 {
                    times[i].push(elapsed);
                }
                let result = (count, p.into_iter().map(f32::to_bits).collect::<Vec<_>>());
                assert!(reference.get_or_insert_with(|| result.clone()) == &result);
            }
        }
        for (pool, mut samples) in pools.iter().zip(times) {
            samples.sort_unstable();
            eprintln!(
                "{} workers median {:?}, 7 runs",
                pool.current_num_threads(),
                samples[3]
            );
        }
    }

    #[test]
    fn bulk_rows_preserve_sorted_order_and_bound_sparse_scratch() {
        for (edges, dense) in [
            ([(9, 8), (5, 8), (10, 9), (5, 7)], true),
            ([(u32::MAX, 8), (5, 8), (10, 9), (0, 7)], false),
        ] {
            let index = BulkIndex::new(edges.into_iter(), edges.len());
            let mut expected: Vec<_> = edges.into_iter().flat_map(|(a, b)| [a, b]).collect();
            expected.sort_unstable();
            expected.dedup();
            assert_eq!(index.ids, expected);
            assert_eq!(!index.positions.is_empty(), dense);
            for (pos, &id) in expected.iter().enumerate() {
                assert_eq!(index.position(id) as usize, pos);
            }
        }
        assert!(std::mem::size_of::<LiveEdge>() <= 32);
    }

    #[test]
    fn a_step_publishes_its_counts_for_the_metrics_reader() {
        let stats = FieldStats {
            active_chunks: 4,
            live_edges: 9,
            touched_chunks: 2,
            ..FieldStats::default()
        };
        publish_field_counts("test_field_counts", &stats);
        let stats = FieldStats {
            active_chunks: 5,
            ..stats
        };
        publish_field_counts("test_field_counts", &stats);
        let row = field_counts()
            .into_iter()
            .find(|r| r.0 == "test_field_counts");
        assert_eq!(row, Some(("test_field_counts", 5, 9, 2)));
    }
}
