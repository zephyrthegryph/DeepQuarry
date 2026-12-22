//! Turf gas on the R6 field framework (`simulation.md` §1, §4).
//!
//! This module is pure (no `byondapi`): the cell value, the commands DM
//! sends, the flux law, the local reaction check and the channels. The DLL
//! side (`world.rs`) owns the [`Sim`](vg_core::sim::Sim) the field runs in.
//!
//! # The cell
//! A [`GasCell`] holds the conserved quantities, the moles of every gas and
//! the thermal energy (J), plus values `refresh` caches for channels and
//! DM reads: total moles, temperature and pressure. The cell's volume is the
//! geometry capacity. Space and planet atmospheres are reservoir cells
//! (geometry flag): the flux never changes them, and what flows in is
//! booked in the field's ledger.
//!
//! # The flux
//! Pressure movement is solved implicitly on live connections. Diffusion
//! exchanges each present species and energy explicitly, limiting outgoing
//! quantities by the donor's face share. Sparse trace removal runs at
//! publication with a separate conserved loss ledger.

use crate::gas::Moles;
use crate::gate::specific_heat;
use vg_core::field::kernel;
use vg_core::field::{FieldKind, Side};
use vg_core::owner::{Applied, Domain};

use crate::gas::constants::{
	CELL_VOLUME, GAS_MIN_MOLES, MINIMUM_HEAT_CAPACITY, R_IDEAL_GAS_EQUATION, TCMB,
};
use crate::gas::ids::GAS_COUNT;

/// Traces below this many moles are removed once per published frame.
pub const TRACE_FLOOR: f32 = 1.0e-6;
/// Built-in gas lanes in the compatibility channels.
pub const N: usize = GAS_COUNT;
/// Conserved quantities per cell: every gas, then energy.
pub const Q: usize = N + 1;

/// Specific heat of each gas (J/(mol K)), by gas ID. Gas IDs are fixed at
/// compile time (`ids.rs`), so their heat capacities are too; the gas
/// registry checks DM's `specific_heat` against this table at boot.
pub const SPECIFIC_HEATS: [f32; N] = [
	20.0,   // oxygen
	20.0,   // nitrogen
	30.0,   // carbon dioxide
	200.0,  // plasma
	40.0,   // water vapor
	2000.0, // hypernoblium
	40.0,   // nitrous oxide
	10.0,   // nitrium
	10.0,   // tritium
	20.0,   // bz
	80.0,   // pluoxium
	20.0,   // miasma
	600.0,  // freon
	15.0,   // hydrogen
	10.0,   // healium
	30.0,   // proto nitrate
	350.0,  // zauker
	175.0,  // halon
	15.0,   // helium
	1.0,    // antinoblium
	34.0,   // methane
	30.0,   // volatile fuel
	34.0,   // chlorine
	36.0,   // ammonia
];

/// Bulk-flow conductance, mol/(s kPa) per unit `p/n`: the pair's pressure
/// difference relaxes at `G (pa/na + pb/nb)` per second (about `2G` for two
/// standard cells, `G` against vacuum).
pub const BULK_CONDUCTANCE: f32 = 4.0;
/// The implicit bulk flow's conductance rises with the gap: `BULK_CONDUCTANCE (1 + |dp| / GAP_PRESSURE)`, at most `GAP_FACTOR_MAX`
/// times it. A pumped loop's kilopascal flows as before; a breach-sized gap drains faster. Stable at any value (the solve is implicit).
pub const GAP_PRESSURE: f32 = 20.0;
pub const GAP_FACTOR_MAX: f32 = 4.0;
/// Diffusion conductance, L/s: two standard cells relax their
/// concentration difference at `DIFFUSION_RATE` per second.
pub const DIFFUSION_RATE: f32 = 1.15;
const DIFFUSION_CONDUCTANCE: f32 = DIFFUSION_RATE * CELL_VOLUME / 2.0;

/// An edge sleeps below this difference in any gas, per standard cell (mol).
pub const SETTLED_MOLES: f32 = 0.05;
/// ... and below this temperature difference (K), unless a side is nearly empty.
pub const SETTLED_KELVIN: f32 = 0.5;
/// Revision bands (as machines' dirty observations: 0.5 kPa, 0.5 K; and
/// 0.05 mol in total).
pub const REVISION_KPA: f32 = 0.5;
pub const REVISION_KELVIN: f32 = 0.5;
pub const REVISION_MOLES: f32 = 0.05;
/// Planet cells relax this fraction of the way back to their baseline each
/// frame.
const PLANET_RELAX: f32 = 0.25;

/// Cell flags.
pub mod flags {
	/// DM changed the cell since the last frame (its visuals must be
	/// refreshed even if the frame's start and end look alike).
	pub const TOUCHED: u8 = 4;
}

/// No reaction is ready ([`GasCell::ready`]'s sentinel).
pub const NO_REACTION: u32 = u32::MAX;

/// One turf's gas.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "checkpoint", derive(serde::Serialize, serde::Deserialize))]
pub struct GasCell {
	/// Moles of each gas, by gas ID.
	pub moles: Moles<f32>,
	/// Thermal energy, J (`heat capacity * temperature`).
	pub energy: f32,
	/// Cached by `refresh` (and kept when the cell empties).
	pub temperature: f32,
	/// Cached by `refresh`, kPa.
	pub pressure: f32,
	/// Cached by `refresh`.
	pub total: f32,
	/// DM's `revision()`: bumped when pressure, temperature or total moles
	/// (indices 0, 1, 2) leave the band around their values at the last
	/// bump (the same bands as machines' dirty observations), never on
	/// settling drift. `core::watch::revision::BandRevision` (`rust_core.md` §15, merged into `watch` per `rust_architecture.md` §4.7)
	/// so this bookkeeping isn't reimplemented per domain.
	pub bands: vg_core::watch::revision::BandRevision<3>,
	/// [`flags`].
	pub flags: u8,
	/// Planet atmosphere id (0: none). Planet cells are reservoirs that DM
	/// may disturb; the gas world relaxes them back to their atmosphere.
	pub planet: u8,
	/// Visible-gas signature (a changed signature is a `VisualChange`).
	pub vis: u16,
	/// `vis` as of the last emitted `GasEvent::CellVisualChange`
	/// (`laws::CellVisualChangeLaw`'s own edge-detection state, since a law
	/// only sees the current step's value, not the previous one).
	pub last_vis: u16,
	/// The dense registry index of the highest-priority reaction the last
	/// `local` step found ready ([`NO_REACTION`]: none). Set by
	/// `TurfGas::local`, read by the world to emit
	/// `EventKind::ReactionReady` - the pure gating law's only output,
	/// replacing the old flag-only "check this cell" signal.
	pub ready: u32,
}

impl Default for GasCell {
	fn default() -> Self {
		Self {
			moles: Moles::new(),
			energy: 0.0,
			temperature: TCMB,
			pressure: 0.0,
			total: 0.0,
			// Baseline at vacuum's own values, so a registered vacuum cell is equal to the default (its chunk is
			// never allocated) instead of being bumped once away from it.
			bands: vg_core::watch::revision::BandRevision::starting_at([0.0, TCMB, 0.0]),
			flags: 0,
			planet: 0,
			vis: 0,
			last_vis: 0,
			ready: NO_REACTION,
		}
	}
}

/// Heat capacity of a mole vector, J/K.
#[must_use]
pub fn heat_capacity(moles: &Moles<f32>) -> f32 {
	moles
		.entries()
		.fold(0.0, |acc, (id, n)| specific_heat(id).mul_add(n, acc))
}

/// Temperature from energy, keeping `fallback` when there is no gas.
#[must_use]
pub fn temperature_of(moles: &Moles<f32>, energy: f32, fallback: f32) -> f32 {
	let c = heat_capacity(moles);
	if c > MINIMUM_HEAT_CAPACITY {
		(energy / c).max(TCMB)
	} else {
		fallback
	}
}

impl vg_core::thermo::Thermal for GasCell {
	fn thermal(&self, _volume: f32) -> (f32, f32) {
		(self.temperature_now(), self.heat_capacity())
	}

	/// Never cools below TCMB; marks the cell touched like a DM write.
	fn add_heat(&mut self, joules: f32, volume: f32) {
		self.energy = (self.energy + joules).max(self.heat_capacity() * TCMB);
		self.refresh_in(volume);
	}
}

impl GasCell {
	/// A cell holding `moles` at `temperature`.
	#[must_use]
	pub fn new(moles: impl Into<Moles<f32>>, temperature: f32) -> Self {
		let mut moles = moles.into();
		moles.retain_positive(0.);
		let temperature = if temperature.is_finite() {
			temperature.max(TCMB)
		} else {
			TCMB
		};
		let mut cell = Self {
			energy: heat_capacity(&moles) * temperature,
			moles,
			temperature,

			..Self::default()
		};
		cell.refresh_in(CELL_VOLUME);
		cell
	}

	#[must_use]
	pub fn total_moles(&self) -> f32 {
		self.moles.iter().sum()
	}

	#[must_use]
	pub fn heat_capacity(&self) -> f32 {
		heat_capacity(&self.moles)
	}

	/// The live temperature (not the cached one).
	#[must_use]
	pub fn temperature_now(&self) -> f32 {
		temperature_of(&self.moles, self.energy, self.temperature)
	}

	/// The partial pressure of gas `id` (kPa) from the cached pressure and total: its share of the moles times the pressure.
	#[must_use]
	pub fn partial_pressure(&self, id: usize) -> f32 {
		let gas = self.moles.pressure_moles();
		if gas > 0.0 && crate::gate::pressure_bearing(id) {
			self.moles[id] / gas * self.pressure
		} else {
			0.0
		}
	}

	/// DM's contaminant pressure channel includes registered custom species.
	pub fn trace_pressure(&self) -> f32 {
		let mut pressure = self.partial_pressure(crate::gas::ids::GAS_NITROUS_OXIDE)
			+ self.partial_pressure(crate::gas::ids::GAS_VOLATILE_FUEL);
		const CONTAMINANT: u32 = 4;
		if self.total > 0.0 {
			let mut registry = None;
			for (id, _) in self.moles.entries().filter(|(id, _)| *id >= N) {
				let gases = registry.get_or_insert_with(crate::gate::current);
				if gases
					.as_ref()
					.and_then(|g| g.gases.get(id))
					.is_some_and(|g| g.flags & CONTAMINANT != 0)
				{
					pressure += self.partial_pressure(id);
				}
			}
		}
		pressure
	}

	/// Keep the 24 original lanes and append a 64-bit fingerprint of the
	/// sorted custom species. Splitting it into u16s avoids f32 precision
	/// loss or NaN and preserves the existing COMPOSITION wake reason.
	pub fn composition_watch(&self, out: &mut [f32]) {
		out.fill(0.0);
		let mut hash = 0u64;
		for (id, n) in self.moles.entries() {
			if id < N {
				out[id] = n;
				continue;
			}
			let band = (n / 0.05).round().to_bits();
			let key = ((id as u64) << 32) | u64::from(band);
			hash = (hash ^ key)
				.rotate_left(19)
				.wrapping_mul(0x9e37_79b1_85eb_ca87);
		}
		for part in &mut out[N..] {
			*part = f32::from(hash as u16);
			hash >>= 16;
		}
	}

	/// The live pressure in `volume` litres.
	#[must_use]
	pub fn pressure_in(&self, volume: f32) -> f32 {
		if volume <= 0.0 {
			return 0.0;
		}
		self.moles.pressure_moles() * R_IDEAL_GAS_EQUATION * self.temperature_now() / volume
	}

	/// Whether commands never change this cell: space and immutable air are reservoirs (the geometry's flag, so a
	/// vacuum cell is the default value and its chunk is never allocated) with no planet atmosphere to relax back to.
	/// A planet cell is a reservoir DM may disturb.
	#[must_use]
	pub fn immutable_in(&self, geom: &vg_core::field::Geom) -> bool {
		geom.reservoir && self.planet == 0
	}

	/// Recomputes the cached values for `volume`, bumping the revision if
	/// they moved.
	pub fn refresh_in(&mut self, volume: f32) {
		let total = self.total_moles();
		let temperature = self.temperature_now();
		let pressure = if volume > 0.0 {
			self.moles.pressure_moles() * R_IDEAL_GAS_EQUATION * temperature / volume
		} else {
			0.0
		};
		self.band_check(Some(pressure), temperature, total);
		self.total = total;
		self.temperature = temperature;
		self.pressure = pressure;
		self.vis = vis_signature(&self.moles);
	}

	/// DM's `revision()`.
	#[must_use]
	pub const fn revision(&self) -> u32 {
		self.bands.revision
	}

	/// Bumps the revision when a value left its band (`None`: pressure
	/// unknown here, as in `Domain::apply`, which has no volume).
	fn band_check(&mut self, pressure: Option<f32>, temperature: f32, total: f32) {
		self.bands.update(
			[pressure, Some(temperature), Some(total)],
			[REVISION_KPA, REVISION_KELVIN, REVISION_MOLES],
		);
	}

	/// Remove numerical residues with their share of the thermal energy.
	pub fn prune_traces(&mut self) -> Option<GasFlux> {
		let mut lost = Moles::new();
		for (id, n) in self.moles.entries() {
			if n <= TRACE_FLOOR {
				lost[id] = n;
			}
		}
		if lost.entries().next().is_none()
			&& (self.energy == 0.0 || self.moles.entries().next().is_some())
		{
			return None;
		}
		let old = self.energy;
		self.moles.retain_positive(TRACE_FLOOR);
		let left = self.heat_capacity();
		self.energy = if left > 0.0 {
			old * (left / (left + heat_capacity(&lost)))
		} else {
			0.0
		};
		Some(GasFlux::from_parts(lost, old - self.energy))
	}

	pub fn amounts(&self) -> GasFlux {
		GasFlux::from_parts(self.moles.clone(), self.energy)
	}
	fn add_amounts(&mut self, amounts: &GasFlux) -> f32 {
		let mut shortfall = 0.;
		for (id, d) in amounts.moles.entries() {
			let v = self.moles[id] + d;
			if !v.is_finite() {
				continue;
			}
			if v < 0. {
				shortfall -= v
			}
			self.moles[id] = v.max(0.);
		}
		self.moles.retain_positive(0.);
		let energy = self.energy + amounts.energy;
		if energy.is_finite() {
			self.energy = energy.max(0.)
		}
		shortfall
	}
}
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "checkpoint", derive(serde::Serialize, serde::Deserialize))]
pub struct GasFlux {
	pub moles: Moles<f32>,
	pub energy: f32,
}
impl GasFlux {
	pub fn from_parts(moles: Moles<f32>, energy: f32) -> Self {
		Self { moles, energy }
	}
	fn scaled(mut self, k: f32) -> Self {
		self.moles.map_values(|_, v| v * k);
		self.energy *= k;
		self
	}
}
impl From<[f32; Q]> for GasFlux {
	fn from(values: [f32; Q]) -> Self {
		Self::from_parts(
			Moles::from(std::array::from_fn::<_, N, _>(|i| values[i])),
			values[N],
		)
	}
}
impl std::ops::Neg for GasFlux {
	type Output = Self;
	fn neg(self) -> Self {
		self.scaled(-1.)
	}
}
impl std::ops::Add for GasFlux {
	type Output = Self;
	fn add(mut self, other: Self) -> Self {
		for (id, v) in other.moles.entries() {
			self.moles[id] += v;
		}
		self.energy += other.energy;
		self
	}
}

/// Commands DM sends to a turf's gas. Absolute amounts computed on the main
/// thread (`rust_core.md` §3.2): DM keeps exactly what it computed.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "checkpoint", derive(serde::Serialize, serde::Deserialize))]
pub enum GasCmd {
	/// Adds (or, negative, removes) moles and energy. A removal that finds
	/// less than DM saw clamps at zero and reports the shortfall (§3.10).
	Delta(GasFlux),
	/// Sets the planet atmosphere id (planet cells relax back to it).
	Planet(u8),
}

/// The turf gas field.
pub struct TurfGas;

impl Domain for TurfGas {
	type Value = GasCell;
	type Command = GasCmd;
	const NAME: &'static str = "gas";

	fn apply(value: &mut GasCell, cmd: &GasCmd) -> Applied {
		match cmd {
			GasCmd::Delta(d) => {
				// Space and immutable air are refused where the command is submitted (`immutable_in`): the cell
				// does not know its geometry.
				let shortfall = value.add_amounts(d);
				// A committed reaction may have consumed only part of its
				// reactant. Recheck this publication even at equilibrium.
				if d.energy != 0.0 || d.moles.iter().any(|&n| n != 0.0) {
					value.ready = NO_REACTION;
				}
				let (t, n) = (value.temperature_now(), value.total_moles());
				value.band_check(None, t, n);
				value.flags |= flags::TOUCHED;
				Applied { shortfall }
			}
			GasCmd::Planet(p) => {
				value.planet = *p;
				Applied::default()
			}
		}
	}
}

/// Pressure's derivative in moles, `p / n` (0 for a reservoir or an empty
/// side: a reservoir's pressure never moves). Used only for [`stiffness`]:
/// the flux itself is core's `kernel::pressure_flow`, which takes the raw
/// pressures.
fn dp_dn(side: &Side<'_, GasCell>, p: f32) -> f32 {
	let n = side.cell.total_moles();
	if side.reservoir || n <= GAS_MIN_MOLES {
		0.0
	} else {
		p / n
	}
}

/// Equal up to a few `f32` ulps.
fn close(a: f32, b: f32) -> bool {
	(a - b).abs() <= 1e-6 * a.abs().max(b.abs())
}

impl FieldKind for TurfGas {
	const GEOMETRY_NAME: &'static str = "gas_geometry";
	const QUANTITIES: usize = Q;
	type Flux = GasFlux;

	fn quantity_count() -> usize {
		crate::gate::gas_count() + 1
	}

	fn profile(
		cells: &vg_core::cow::CowStore<GasCell>,
		geom: &vg_core::cow::CowStore<vg_core::field::Geom>,
	) {
		let mut occupancy = [0usize; 5];
		let mut largest = 0;
		for chunk in 0..geom.layout().chunk_count() {
			let Some(shapes) = geom.chunk(chunk) else {
				continue;
			};
			let values = cells.chunk(chunk);
			for (i, g) in shapes.iter().enumerate() {
				if !g.is_node() || g.reservoir {
					continue;
				}
				let count = values
					.as_ref()
					.map_or(0, |v| v.get(i).moles.entries().count());
				occupancy[count.min(4)] += 1;
				largest = largest.max(count);
			}
		}
		eprintln!("[gas-census] species_0_to_4plus={occupancy:?} largest={largest} registry={} cells={:?} geometry={:?}",
			crate::gate::gas_count(), cells.memory(), geom.memory());
	}

	fn extra_totals(flux: &GasFlux, out: &mut Vec<(usize, f64)>) {
		out.extend(
			flux.moles
				.entries()
				.filter(|(id, _)| *id >= N)
				.map(|(id, n)| (id + 1, f64::from(n))),
		);
	}
	fn prune(cell: &mut GasCell) -> Option<GasFlux> {
		cell.prune_traces()
	}

	fn flux(a: Side<'_, GasCell>, b: Side<'_, GasCell>, dt: f32) -> GasFlux {
		let inv = a.inv_capacity + b.inv_capacity;
		if inv <= 0.0 {
			return GasFlux::default();
		}
		let rate = (DIFFUSION_CONDUCTANCE * dt).min(inv.recip());
		let transfer = |x: f32, y: f32| {
			let gradient = x / a.capacity - y / b.capacity;
			let q = rate * gradient;
			if !q.is_finite() {
				0.0
			} else if q > 0.0 {
				q.min((x * a.share).max(0.0))
			} else {
				q.max(-(y * b.share).max(0.0))
			}
		};
		let mut moles = Moles::new();
		for (id, x, y) in a.cell.moles.pairs(&b.cell.moles) {
			let moved = transfer(x, y);
			if moved != 0.0 {
				moles[id] = moved;
			}
		}
		GasFlux::from_parts(moles, transfer(a.cell.energy, b.cell.energy))
	}

	fn apply_flux(cell: &mut GasCell, flux: GasFlux) {
		cell.add_amounts(&flux);
	}

	fn reserve(cell: &mut GasCell, cmd: &GasCmd) -> bool {
		if let GasCmd::Delta(d) = cmd {
			let energy = cell.energy + d.energy;
			if !energy.is_finite()
				|| energy < 0.0
				|| d.moles.entries().any(|(i, n)| {
					let next = cell.moles[i] + n;
					!next.is_finite() || next < 0.0
				}) {
				return false;
			}
		}
		Self::apply(cell, cmd).shortfall == 0.0
	}

	fn settled(a: Side<'_, GasCell>, b: Side<'_, GasCell>) -> bool {
		let (sa, sb) = (CELL_VOLUME / a.capacity, CELL_VOLUME / b.capacity);
		let moles = a
			.cell
			.moles
			.pairs(&b.cell.moles)
			.all(|(_, x, y)| (x * sa - y * sb).abs() < SETTLED_MOLES);

		if !moles {
			return false;
		}
		let (na, nb) = (a.cell.total_moles(), b.cell.total_moles());
		na < SETTLED_MOLES
			|| nb < SETTLED_MOLES
			|| (a.cell.temperature_now() - b.cell.temperature_now()).abs() < SETTLED_KELVIN
	}

	fn stiffness(a: Side<'_, GasCell>, b: Side<'_, GasCell>) -> f32 {
		// Diffusion only: the bulk flow is the implicit solve's (stable at any gap and step).
		kernel::exchange_stiffness(DIFFUSION_CONDUCTANCE, a.inv_capacity, b.inv_capacity)
	}

	// Mild gradients can take the full implicit step. Large gaps and
	// breaches request finer intervals until the pressure front subsides.
	fn bulk_hz(gap: f32) -> u32 {
		if gap >= 80.0 {
			60
		} else if gap >= 40.0 {
			30
		} else if gap >= 20.0 {
			10
		} else {
			0
		}
	}

	const IMPLICIT_BULK: bool = true;
	const VENTS_TO_SPACE: bool = true;

	fn bulk_potential(side: Side<'_, GasCell>) -> (f32, f32) {
		let p = side.cell.pressure_in(side.capacity);
		(p, dp_dn(&side, p))
	}

	fn bulk_conductance(gap: f32) -> f32 {
		(BULK_CONDUCTANCE * (1.0 + gap.abs() / GAP_PRESSURE)).min(BULK_CONDUCTANCE * GAP_FACTOR_MAX)
	}

	fn bulk_held(cell: &GasCell) -> f32 {
		cell.total_moles()
	}

	fn bulk_move(a: Side<'_, GasCell>, b: Side<'_, GasCell>, amount: f32) -> GasFlux {
		let (up, sign) = if amount > 0.0 { (a, 1.0) } else { (b, -1.0) };
		let amounts = up.cell.amounts();
		let carried: f32 = amounts.moles.iter().sum();
		if carried <= 0.0 {
			return GasFlux::default();
		}
		// No per-edge share cap: the implicit solve already balances every cell (its end pressures are a stable solution), and a cap
		// per advance would throttle a breach to one share of a cell per step.
		let fraction = (amount.abs() / carried).min(1.0);
		amounts.scaled(sign * fraction)
	}

	fn local(cell: &mut GasCell, _capacity: f32, _dt: f32) -> bool {
		// The post-field laws visit the next active set. A cell that just
		// reached pressure equilibrium must still deliver its final event.
		// Do not pin an entire stable chunk awake on an unchanged recipe.
		let previous = cell.ready;
		cell.ready = crate::gate::ready(cell).map_or(NO_REACTION, |i| i as u32);
		cell.ready != NO_REACTION && previous != cell.ready
	}

	fn pending_event(cell: &GasCell) -> bool {
		cell.last_vis != cell.vis
	}

	/// A planet cell relaxes [`PLANET_RELAX`] of the way back to its
	/// planet's baseline (`crate::planet`) each frame, until within the
	/// settling bands.
	fn relax(cell: &mut GasCell, capacity: f32, _dt: f32) -> bool {
		let Some(base) = crate::planet::baseline(cell.planet) else {
			return false;
		};
		let mut settled = true;
		let old = cell.moles.clone();
		for (id, _, b) in old.pairs(&base.moles) {
			let m = &mut cell.moles[id];
			*m += (b - *m) * PLANET_RELAX;
			if (*m - b).abs() > GAS_MIN_MOLES * 10.0 {
				settled = false;
			} else {
				*m = b;
			}
		}
		cell.moles.retain_positive(0.0);
		cell.energy += (base.energy - cell.energy) * PLANET_RELAX;
		if (cell.energy - base.energy).abs() > 1.0 {
			settled = false;
		} else {
			cell.energy = base.energy;
		}
		cell.refresh_in(capacity.max(1.0));
		!settled
	}

	// Idle stride: up to 4 steps per advance while every awake chunk changes by under 5e-4 of its moles and energy per advance.
	const MAX_STRIDE: u32 = 4;
	const STRIDE_TOLERANCE: f32 = 5.0e-4;

	fn relative_change(before: &GasCell, after: &GasCell) -> f32 {
		let size: f32 = before.moles.iter().sum::<f32>().max(1.0e-3);
		let moved: f32 = before
			.moles
			.pairs(&after.moles)
			.map(|(_, x, y)| (x - y).abs())
			.sum();
		let energy = (before.energy - after.energy).abs()
			/ before.energy.abs().max(after.energy.abs()).max(1.0);
		(moved / size).max(energy)
	}

	fn quiet(before: &GasCell, after: &GasCell) -> bool {
		close(before.energy, after.energy)
			&& before
				.moles
				.pairs(&after.moles)
				.all(|(_, x, y)| close(x, y))
	}

	fn refresh(cell: &mut GasCell, capacity: f32) {
		cell.refresh_in(capacity);
	}

	fn totals(cell: &GasCell, out: &mut [f64]) {
		accumulate(&cell.moles, cell.energy, out);
	}

	fn flux_totals(flux: &GasFlux, out: &mut [f64]) {
		accumulate(&flux.moles, flux.energy, out);
	}
}

fn accumulate(moles: &Moles<f32>, energy: f32, out: &mut [f64]) {
	for (id, n) in moles.entries() {
		let slot = if id < N { id } else { id + 1 };
		if let Some(v) = out.get_mut(slot) {
			*v += f64::from(n)
		}
	}
	out[N] += f64::from(energy);
}

vg_core::channels! { pub mod gas_ch for TurfGas {
	PRESSURE: Scalar<Kpa> hysteresis 0.5 => |c, o| o[0] = c.pressure,
	TEMPERATURE: Scalar<Kelvin> hysteresis 0.5 => |c, o| o[0] = c.temperature,
	MOLES: Scalar<Moles> hysteresis 0.1 => |c, o| o[0] = c.total,
	OXYGEN: Scalar<Moles> hysteresis 0.05 => |c, o| o[0] = c.moles[crate::gas::ids::GAS_OXYGEN],
	PLASMA: Scalar<Moles> hysteresis 0.05 => |c, o| o[0] = c.moles[crate::gas::ids::GAS_PLASMA],
	CARBON_DIOXIDE: Scalar<Moles> hysteresis 0.05 => |c, o| o[0] = c.moles[crate::gas::ids::GAS_CARBON_DIOXIDE],
	COMPOSITION: Vector(28)<Moles> hysteresis 0.05 => |c, o| c.composition_watch(o),
	// Partial pressures (kPa) of the gases a breather's lungs and skin react to: what a breather's band watch
	// (code/modules/mob/living/carbon/breath_watch.dm) follows, so a turf reports only the crossings of the levels
	// its breathers care about. Appended after COMPOSITION: the channels above keep their ids (CH_GAS_* in DM).
	O2_KPA: Scalar<Kpa> hysteresis 0.01 => |c, o| o[0] = c.partial_pressure(crate::gas::ids::GAS_OXYGEN),
	N2_KPA: Scalar<Kpa> hysteresis 0.01 => |c, o| o[0] = c.partial_pressure(crate::gas::ids::GAS_NITROGEN),
	CO2_KPA: Scalar<Kpa> hysteresis 0.01 => |c, o| o[0] = c.partial_pressure(crate::gas::ids::GAS_CARBON_DIOXIDE),
	PLASMA_KPA: Scalar<Kpa> hysteresis 0.01 => |c, o| o[0] = c.partial_pressure(crate::gas::ids::GAS_PLASMA),
	N2O_KPA: Scalar<Kpa> hysteresis 0.01 => |c, o| o[0] = c.partial_pressure(crate::gas::ids::GAS_NITROUS_OXIDE),
	CH4_KPA: Scalar<Kpa> hysteresis 0.01 => |c, o| o[0] = c.partial_pressure(crate::gas::ids::GAS_METHANE),
	FUEL_KPA: Scalar<Kpa> hysteresis 0.01 => |c, o| o[0] = c.partial_pressure(crate::gas::ids::GAS_VOLATILE_FUEL),
	// Moles of the other gases a simple mob's environment limits name (OXYGEN, PLASMA and CARBON_DIOXIDE above).
	NITROGEN: Scalar<Moles> hysteresis 0.05 => |c, o| o[0] = c.moles[crate::gas::ids::GAS_NITROGEN],
	METHANE: Scalar<Moles> hysteresis 0.05 => |c, o| o[0] = c.moles[crate::gas::ids::GAS_METHANE],
	// A combined band: oxygen and CO2 partial pressures summed. A skin breather (alraune) lives on either, so its
	// breath fails only when the two together fall under its minimum.
	O2_CO2_KPA: Scalar<Kpa> hysteresis 0.01 => |c, o| o[0] = c.partial_pressure(crate::gas::ids::GAS_OXYGEN) + c.partial_pressure(crate::gas::ids::GAS_CARBON_DIOXIDE),
	// Nitrous oxide and volatile fuel partial pressures summed: an air alarm's "other" trace-gas limit (code/content/machinery/air_alarm.dm).
	TRACE_KPA: Scalar<Kpa> hysteresis 0.01 => |c, o| o[0] = c.trace_pressure(),
	// The chemistry gases a breather's lungs react to (code/domains/body/breath_profile.dm breathe_irritant_gases()).
	CL2_KPA: Scalar<Kpa> hysteresis 0.01 => |c, o| o[0] = c.partial_pressure(crate::gas::ids::GAS_CHLORINE),
	NH3_KPA: Scalar<Kpa> hysteresis 0.01 => |c, o| o[0] = c.partial_pressure(crate::gas::ids::GAS_AMMONIA),
}}
const _: () = assert!(
	N + 4 == 28,
	"COMPOSITION includes four custom fingerprint words"
);

/// Visible-gas signature: which gases are visible and at which step. The
/// thresholds are registry data (`gate.rs`); a zero signature is "nothing
/// visible".
#[must_use]
pub fn vis_signature(moles: &Moles<f32>) -> u16 {
	crate::gate::vis_signature(moles)
}

/// A pair of cells for kernel tests and benches: `(cell, volume, reservoir)`.
#[cfg(test)]
pub(crate) fn side<'a>(cell: &'a GasCell, volume: f32, reservoir: bool) -> Side<'a, GasCell> {
	Side {
		cell,
		capacity: volume,
		inv_capacity: if reservoir { 0.0 } else { 1.0 / volume },
		reservoir,
		share: if reservoir { f32::INFINITY } else { 1.0 / 6.0 },
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::gas::ids::{GAS_NITROGEN, GAS_OXYGEN, GAS_PLASMA};

	fn air(scale: f32, t: f32) -> GasCell {
		let mut m = [0.0; N];
		m[GAS_OXYGEN] = 21.8 * scale;
		m[GAS_NITROGEN] = 82.1 * scale;
		GasCell::new(m, t)
	}

	fn sum(f: &GasFlux, g: &GasFlux) -> f32 {
		f.moles
			.pairs(&g.moles)
			.map(|(_, a, b)| (a + b).abs())
			.sum::<f32>()
			+ (f.energy + g.energy).abs()
	}

	#[test]
	fn flux_is_antisymmetric() {
		let (x, y) = (air(1.0, 293.0), air(0.3, 350.0));
		for dt in [0.05, 0.5, 5.0] {
			let f = TurfGas::flux(side(&x, 2500.0, false), side(&y, 2500.0, false), dt);
			let g = TurfGas::flux(side(&y, 2500.0, false), side(&x, 2500.0, false), dt);
			assert!(sum(&f, &g) < 1e-3, "{f:?} {g:?}");
		}
	}

	#[test]
	fn flux_never_overshoots_pressure_equality() {
		let (x, y) = (air(3.0, 293.0), air(0.0, 293.0));
		for dt in [0.1, 1.0, 100.0] {
			let f = TurfGas::flux(side(&x, 2500.0, false), side(&y, 2500.0, false), dt);
			let (mut a, mut b) = (x.clone(), y.clone());
			TurfGas::apply_flux(&mut a, -f.clone());
			TurfGas::apply_flux(&mut b, f);
			assert!(
				a.pressure_in(2500.0) >= b.pressure_in(2500.0) - 1e-2,
				"dt {dt}"
			);
			assert!(a.moles.iter().all(|&m| m >= 0.0));
		}
	}

	#[test]
	fn vacuum_drains_exponentially() {
		let x = air(1.0, 293.0);
		let space = GasCell::default();
		let f = TurfGas::flux(side(&x, 2500.0, false), side(&space, 2500.0, true), 0.5);
		let moved: f32 = f.moles.iter().sum();
		// At most half the donor's share per kernel pair, and a real amount.
		assert!(
			moved > 0.0 && moved <= x.total_moles() / 6.0 + 1e-3,
			"{moved}"
		);
		// Nothing flows out of vacuum.
		let back = TurfGas::flux(side(&space, 2500.0, true), side(&x, 2500.0, false), 0.5);
		assert!(back.moles.iter().all(|v| *v <= 0.0));
	}

	#[test]
	fn diffusion_mixes_composition_at_equal_pressure() {
		let mut m = [0.0; N];
		m[GAS_PLASMA] = 103.9;
		let (x, y) = (GasCell::new(m, 293.0), air(1.0, 293.0));
		let f = TurfGas::flux(side(&x, 2500.0, false), side(&y, 2500.0, false), 0.5);
		assert!(f.moles[GAS_PLASMA] > 0.0 && f.moles[GAS_OXYGEN] < 0.0);
		assert!(!TurfGas::settled(
			side(&x, 2500.0, false),
			side(&y, 2500.0, false)
		));
		assert!(TurfGas::settled(
			side(&y, 2500.0, false),
			side(&y, 2500.0, false)
		));
	}

	#[test]
	fn delta_clamps_and_reports_the_shortfall() {
		let mut c = air(1.0, 293.0);
		let mut d = [0.0; Q];
		d[GAS_OXYGEN] = -30.0;
		let applied = TurfGas::apply(&mut c, &GasCmd::Delta(d.into()));
		assert_eq!(c.moles[GAS_OXYGEN], 0.0);
		assert!((applied.shortfall - 8.2).abs() < 1e-3);
	}

	#[test]
	fn vacuum_is_the_default_cell_and_immutability_is_the_geometrys() {
		use vg_core::field::Geom;
		let space = GasCell::new([0.0; N], TCMB);
		assert_eq!(
			space,
			GasCell::default(),
			"a registered vacuum cell is the default value"
		);
		assert!(space.immutable_in(&Geom::reservoir(2500.0)));
		assert!(!space.immutable_in(&Geom::cell(2500.0)));
		let mut planet = space;
		planet.planet = 3;
		assert!(
			!planet.immutable_in(&Geom::reservoir(2500.0)),
			"planet cells are reservoirs DM may disturb"
		);
	}
}
