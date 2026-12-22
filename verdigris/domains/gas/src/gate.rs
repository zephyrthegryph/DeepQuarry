//! The gas registry: every gas's data and every reaction's requirements, as
//! DM registered them at boot (and on the rare `update_reactions`). One
//! immutable table published as an `Arc` behind an uncontended read lock:
//! the turf field reads it on frame threads (the "can react" check and the
//! visual signature), mixtures on the main thread.

use crate::gas::Moles;
use std::sync::{Arc, RwLock};

use crate::cell::{heat_capacity, temperature_of, GasCell, N};
use crate::gas::constants::{FACTOR_GAS_VISIBLE_MAX, GAS_MIN_MOLES, MOLES_GAS_VISIBLE_STEP};

/// One reaction's requirements (a `/datum/gas_reaction`'s
/// `min_requirements`), with the id DM's reaction datum is cached under.
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "checkpoint", derive(serde::Serialize, serde::Deserialize))]
pub struct Requirement {
	pub id: u64,
	pub min_temp: Option<f32>,
	pub max_temp: Option<f32>,
	pub min_energy: Option<f32>,
	pub min_fire: Option<f32>,
	pub gases: Vec<(usize, f32)>,
}

/// A gas's fire behaviour.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[cfg_attr(feature = "checkpoint", derive(serde::Serialize, serde::Deserialize))]
pub enum Fire {
	#[default]
	None,
	Oxidizer {
		temperature: f32,
		power: f32,
	},
	Fuel {
		temperature: f32,
		burn_rate: f32,
	},
}

/// One gas's registry entry (a `/datum/gas`).
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "checkpoint", derive(serde::Serialize, serde::Deserialize))]
pub struct GasType {
	/// The gas-string id (`"o2"`).
	pub id: Box<str>,
	/// `flags` (bitflags DM filters by).
	pub flags: u32,
	/// kg/mol (`0.0`: none on file).
	pub molar_mass: f32,
	/// Moles above which the gas is visible.
	pub visible: Option<f32>,
	pub fire: Fire,
}

/// The registry.
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "checkpoint", derive(serde::Serialize, serde::Deserialize))]
pub struct Gate {
	/// By gas index (empty until DM registers the roster).
	pub gases: Vec<GasType>,
	/// Highest priority first.
	pub reactions: Vec<Requirement>,
	/// Rules anchored to one required gas, plus unconditional candidates.
	/// Rebuilt once at publication. Empty on uncompiled test fixtures.
	index: Option<ReactionIndex>,
	pub phases: crate::phase::Program,
}

#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "checkpoint", derive(serde::Serialize, serde::Deserialize))]
struct ReactionIndex {
	required: std::collections::BTreeMap<usize, Vec<usize>>,
	other: Vec<usize>,
}

impl ReactionIndex {
	fn compile(rules: &[Requirement]) -> Self {
		let mut index = Self::default();
		for (i, rule) in rules.iter().enumerate() {
			// Prefer rare species over the oxygen/nitrogen pair.
			if let Some((gas, _)) = rule
				.gases
				.iter()
				.filter(|(_, n)| *n > 0.0)
				.max_by_key(|(id, _)| *id)
			{
				index.required.entry(*gas).or_default().push(i);
			} else {
				index.other.push(i);
			}
		}
		index
	}
}

impl Gate {
	fn fire(&self, i: usize) -> Fire {
		self.gases.get(i).map_or(Fire::None, |g| g.fire)
	}

	/// Oxidation power and fuel amount at `temperature`.
	#[must_use]
	pub fn burnability(&self, moles: &Moles<f32>, temperature: f32) -> (f32, f32) {
		let mut acc = (0.0, 0.0);
		for (i, amt) in moles.entries().filter(|(_, a)| *a > GAS_MIN_MOLES) {
			match self.fire(i) {
				Fire::Oxidizer {
					temperature: t,
					power,
				} if temperature > t => {
					acc.0 += amt * (1.0 - t / temperature).max(0.0) * power;
				}
				Fire::Fuel {
					temperature: t,
					burn_rate,
				} if temperature > t => {
					acc.1 += amt * (1.0 - t / temperature).max(0.0) / burn_rate;
				}
				_ => {}
			}
		}
		acc
	}

	fn holds(&self, r: &Requirement, moles: &Moles<f32>, energy: f32, temperature: f32) -> bool {
		r.min_temp.is_none_or(|t| temperature >= t)
			&& r.max_temp.is_none_or(|t| temperature <= t)
			// An omitted species has zero moles, even when it has no inline lane.
			&& r.gases.iter().all(|&(g, v)| moles[g] >= v)
			&& r.min_energy.is_none_or(|e| energy >= e)
			&& r.min_fire.is_none_or(|f| {
				let (oxi, fuel) = self.burnability(moles, temperature);
				oxi.min(fuel) >= f
			})
	}

	/// The index (in [`Gate::reactions`]) of the highest-priority reaction
	/// whose requirements hold, if any: the field's `GasEvent::
	/// CellReactionReady` carries it, and DM resolves it against the same
	/// order it registered its reactions in.
	#[must_use]
	pub fn ready(&self, moles: &Moles<f32>, energy: f32, temperature: f32) -> Option<usize> {
		let holds = |r: &Requirement| self.holds(r, moles, energy, temperature);
		let Some(index) = &self.index else {
			return self.reactions.iter().position(holds);
		};
		let mut first = usize::MAX;
		for ids in std::iter::once(&index.other).chain(
			moles
				.entries()
				.filter(|(_, n)| *n > 0.0)
				.filter_map(|(id, _)| index.required.get(&id)),
		) {
			for &i in ids {
				if i >= first {
					break;
				}
				if holds(&self.reactions[i]) {
					first = i;
					break;
				}
			}
		}
		(first != usize::MAX).then_some(first)
	}

	/// The ids of every reaction whose requirements hold, highest priority
	/// first.
	#[must_use]
	pub fn all_ready(&self, moles: &Moles<f32>, energy: f32, temperature: f32) -> Vec<u64> {
		self.reactions
			.iter()
			.filter(|r| self.holds(r, moles, energy, temperature))
			.map(|r| r.id)
			.collect()
	}

	/// Visible-gas signature of a mole vector (0: nothing visible).
	#[must_use]
	pub fn vis_signature(&self, moles: &Moles<f32>) -> u16 {
		let mut h: u32 = 0;
		for (i, amt) in moles.entries() {
			if let Some(threshold) = self.gases.get(i).and_then(|g| g.visible) {
				if amt > threshold {
					let step = (amt / MOLES_GAS_VISIBLE_STEP)
						.ceil()
						.clamp(1.0, FACTOR_GAS_VISIBLE_MAX) as u32;
					h = h.wrapping_mul(31).wrapping_add((i as u32 + 1) * 64 + step);
				}
			}
		}
		// Keep 0 for "nothing visible".
		if h == 0 {
			0
		} else {
			((h ^ (h >> 16)) as u16).max(1)
		}
	}
}

static GATE: RwLock<Option<Arc<Gate>>> = RwLock::new(None);
static HEATS: RwLock<Vec<(f32, bool)>> = RwLock::new(Vec::new());
static FILTERS: RwLock<Vec<(Vec<usize>, bool, u32)>> = RwLock::new(Vec::new());

#[cfg(feature = "checkpoint")]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct CatalogImage {
    gate: Option<Arc<Gate>>,
    heats: Vec<(f32, bool)>,
    filters: Vec<FilterRow>,
    planets: Vec<(String, GasCell)>,
}

#[cfg(feature = "checkpoint")]
pub fn save_catalog() -> CatalogImage {
    let gate = GATE.read().unwrap_or_else(std::sync::PoisonError::into_inner);
    CatalogImage {
        gate: gate.clone(),
        heats: HEATS.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone(),
        filters: FILTERS.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone(),
        planets: crate::planet::PLANETS.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone(),
    }
}

#[cfg(feature = "checkpoint")]
pub fn restore_catalog(image: CatalogImage) {
    let mut gate = GATE.write().unwrap_or_else(std::sync::PoisonError::into_inner);
    *HEATS.write().unwrap_or_else(std::sync::PoisonError::into_inner) = image.heats;
    *FILTERS.write().unwrap_or_else(std::sync::PoisonError::into_inner) = image.filters;
    *crate::planet::PLANETS.write().unwrap_or_else(std::sync::PoisonError::into_inner) = image.planets;
    *gate = image.gate;
}

/// Publishes the registry.
pub fn install(mut gate: Gate) {
	gate.index = Some(ReactionIndex::compile(&gate.reactions));
	*GATE
		.write()
		.unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Arc::new(gate));
}

/// The registry, if one is installed.
#[must_use]
pub fn current() -> Option<Arc<Gate>> {
	GATE.read()
		.unwrap_or_else(std::sync::PoisonError::into_inner)
		.clone()
}

/// Runs `f` on the registry (an empty one before DM registers it).
pub fn with<T>(f: impl FnOnce(&Gate) -> T) -> T {
	match current() {
		Some(g) => f(&g),
		None => f(&Gate::default()),
	}
}

/// Replaces the reaction table, keeping the gases.
pub fn install_reactions(reactions: Vec<Requirement>) {
	let mut g = current().map(|g| (*g).clone()).unwrap_or_default();
	g.phases = crate::phase::Program::default();
	g.reactions = reactions;
	install(g);
}

/// Replaces the gas roster, keeping the reactions.
pub fn install_gases(gases: Vec<GasType>) {
	let mut g = current().map(|g| (*g).clone()).unwrap_or_default();
	let mut gases = gases;
	if g.gases.len() > N && gases.len() == N {
		gases.extend_from_slice(&g.gases[N..]);
	}
	g.gases = gases;
	install(g);
}

/// The index of the highest-priority reaction ready on this cell.
#[must_use]
pub fn ready(cell: &GasCell) -> Option<usize> {
	if cell.total_moles() <= GAS_MIN_MOLES {
		return None;
	}
	let t = temperature_of(&cell.moles, cell.energy, cell.temperature);
	with(|g| g.ready(&cell.moles, cell.energy, t))
}

/// Visible-gas signature of a mole vector (0: nothing visible).
#[must_use]
pub fn vis_signature(moles: &Moles<f32>) -> u16 {
	if heat_capacity(moles) <= 0.0 {
		return 0;
	}
	with(|g| g.vis_signature(moles))
}

/// The index of a gas string: its DM type path (`"/datum/gas/oxygen"`) or
/// its short id (`"o2"`).
///
/// # Errors
/// If the string names no gas.
pub fn gas_idx_from_string(id: &str) -> eyre::Result<usize> {
	crate::gas::ids::gas_id_for_path(id)
		.or_else(|| with(|g| g.gases.iter().position(|gas| &*gas.id == id)))
		.ok_or_else(|| eyre::eyre!("Invalid gas ID: {id}"))
}

/// The gas index for a numeric `GAS_ID_*` value from DM.
///
/// # Errors
/// If the value is not a gas index.
#[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
pub fn gas_idx_from_value(raw: f32) -> eyre::Result<usize> {
	if raw < 0.0 || raw.fract() != 0.0 || raw as usize >= gas_count() {
		return Err(eyre::eyre!("Invalid gas ID: {raw}"));
	}
	Ok(raw as usize)
}

const FILTER_BASE: u32 = 1 << 24;
pub fn reset_custom() {
	let mut gate = GATE
		.write()
		.unwrap_or_else(std::sync::PoisonError::into_inner);
	if let Some(g) = gate.as_mut() {
		let gate = Arc::make_mut(g);
		gate.gases.truncate(N);
		gate.phases = crate::phase::Program::default();
		gate.reactions.clear();
		gate.index = None;
	}
	HEATS
		.write()
		.unwrap_or_else(std::sync::PoisonError::into_inner)
		.clear();
	FILTERS
		.write()
		.unwrap_or_else(std::sync::PoisonError::into_inner)
		.clear();
}

pub fn gas_count() -> usize {
	N + HEATS
		.read()
		.unwrap_or_else(std::sync::PoisonError::into_inner)
		.len()
}

#[inline]
pub fn specific_heat(id: usize) -> f32 {
	if id < N {
		return crate::cell::SPECIFIC_HEATS[id];
	}
	HEATS
		.read()
		.unwrap_or_else(std::sync::PoisonError::into_inner)
		.get(id - N)
		.map(|row| row.0)
		.unwrap_or(0.)
}

/// The caller supplies a canonical key. Duplicate registration is idempotent
/// only for identical physical properties. Existing samples never change.
pub fn register_substance(gas: GasType, heat: f32) -> Result<usize, String> {
	if gas.id.is_empty()
		|| !heat.is_normal()
		|| heat <= 0.
		|| !gas.molar_mass.is_finite()
		|| gas.molar_mass < 0.
		|| gas.visible.is_some_and(|v| !v.is_finite() || v < 0.)
	{
		return Err("Invalid gas properties".into());
	}
	let mut slot = GATE
		.write()
		.unwrap_or_else(std::sync::PoisonError::into_inner);
	let g = slot
		.as_mut()
		.ok_or("Built-in gases must be installed first")?;
	if let Some(i) = g.gases.iter().position(|existing| existing.id == gas.id) {
		if g.gases[i] == gas && specific_heat(i) == heat {
			return Ok(i);
		}
		return Err("A substance with this identity already has different properties".into());
	}
	let id = g.gases.len();
	let mut heats = HEATS
		.write()
		.unwrap_or_else(std::sync::PoisonError::into_inner);
	if id != N + heats.len() || id >= FILTER_BASE as usize {
		return Err("Invalid or exhausted gas registry".into());
	}
	heats.push((heat, gas.flags & AEROSOL != 0));
	Arc::make_mut(g).gases.push(gas);
	Ok(id)
}

/// Stable custom catalog rows for the disk snapshot. The ordinal is part
/// of every live mixture and must survive reload, even for unused species.
pub type SubstanceRow = (String, u32, f32, Option<f32>, f32);
pub type FilterRow = (Vec<usize>, bool, u32);

pub fn catalog_lengths() -> (usize, usize) {
	let gases = HEATS.read().unwrap_or_else(std::sync::PoisonError::into_inner).len();
	let filters = FILTERS.read().unwrap_or_else(std::sync::PoisonError::into_inner).len();
	(gases, filters)
}

pub fn substance_row(index: usize) -> Option<SubstanceRow> {
	let gate = current()?;
	let gas = gate.gases.get(N + index)?;
	if gas.fire != Fire::None {
		return None;
	}
	Some((gas.id.to_string(), gas.flags, gas.molar_mass, gas.visible, specific_heat(N + index)))
}

pub fn filter_row(index: usize) -> Option<FilterRow> {
	FILTERS.read().unwrap_or_else(std::sync::PoisonError::into_inner).get(index).cloned()
}

/// Restore only at the recorded slot. Do not invoke the host or rebuild a
/// filter from DM values, which may have changed since the slot was made.
pub fn restore_substance(index: usize, row: SubstanceRow) -> Result<(), String> {
	let (id, flags, molar_mass, visible, heat) = row;
	let mut slot = GATE.write().unwrap_or_else(std::sync::PoisonError::into_inner);
	let gate = slot.as_mut().ok_or("Missing base gas roster")?;
	let mut heats = HEATS.write().unwrap_or_else(std::sync::PoisonError::into_inner);
	if index != heats.len() || gate.gases.len() != N + index || id.is_empty()
		|| !heat.is_normal() || heat <= 0. || !molar_mass.is_finite() || molar_mass <= 0.
		|| visible.is_some_and(|v| !v.is_finite() || v <= 0.)
	{
		return Err("Invalid native substance checkpoint".into());
	}
	heats.push((heat, flags & AEROSOL != 0));
	Arc::make_mut(gate).gases.push(GasType { id: id.into(), flags, molar_mass, visible, fire: Fire::None });
	Ok(())
}

pub fn restore_filter(index: usize, row: FilterRow) -> Result<(), String> {
	let count = gas_count();
	let mut filters = FILTERS.write().unwrap_or_else(std::sync::PoisonError::into_inner);
	if index != filters.len() || row.0.iter().any(|&id| id >= count) || row.0.windows(2).any(|p| p[0] >= p[1]) {
		return Err("Invalid native filter checkpoint".into());
	}
	filters.push(row);
	Ok(())
}

pub fn register_filter(ids: Vec<usize>, exclude: bool) -> Result<u32, String> {
	register_filter_with_flags(ids, exclude, 0)
}
pub fn register_filter_with_flags(
	mut ids: Vec<usize>,
	exclude: bool,
	include_flags: u32,
) -> Result<u32, String> {
	let count = gas_count();
	if ids.iter().any(|&i| i >= count) {
		return Err("Unknown species in filter".into());
	}
	ids.sort_unstable();
	ids.dedup();
	let mut filters = FILTERS
		.write()
		.unwrap_or_else(std::sync::PoisonError::into_inner);
	let selector = (ids, exclude, include_flags);
	let idx = filters
		.iter()
		.position(|existing| *existing == selector)
		.unwrap_or(filters.len());
	if idx >= 1 << 23 {
		return Err("Filter registry exhausted".into());
	}
	if idx == filters.len() {
		filters.push(selector)
	}
	Ok(FILTER_BASE + 2 * idx as u32)
}

pub fn filter_matches(mask: u32, id: usize) -> bool {
	if mask == 0 {
		return true;
	}
	if mask < FILTER_BASE {
		return id < N && mask & (1 << id) != 0;
	}
	if mask & 1 != 0 {
		return false;
	}
	let selection = FILTERS
		.read()
		.unwrap_or_else(std::sync::PoisonError::into_inner)
		.get(((mask - FILTER_BASE) / 2) as usize)
		.map(|(ids, exclude, flags)| (ids.binary_search(&id).is_ok(), *exclude, *flags));
	// Release the selector lock before reading the roster. Reset acquires
	// them in the opposite order.
	selection.is_some_and(|(listed, invert, flags)| {
		let matches = listed
			|| (id >= N
				&& flags != 0
				&& with(|g| g.gases.get(id).is_some_and(|s| s.flags & flags != 0)));
		matches != invert
	})
}

/// Suspended droplets carry mass and heat, but exert no ideal gas pressure.
/// Keep in sync with XGM_GAS_AEROSOL. Built-in species need no registry read.
pub const AEROSOL: u32 = 16;
#[inline]
pub fn pressure_bearing(id: usize) -> bool {
	if id < N { return true; }
	!HEATS.read().unwrap_or_else(std::sync::PoisonError::into_inner)
		.get(id - N).is_some_and(|row| row.1)
}
