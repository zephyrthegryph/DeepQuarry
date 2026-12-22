//! Declarative chemistry for airborne matter. DM supplies the recipe and
//! chooses what a deposition does to its turf. Only arithmetic, validation
//! and the sparse wake index live on the native side.
use crate::gas::constants::{GAS_MIN_MOLES, TCMB};
use crate::gas::Mixture;
use crate::gate::{GasType, Requirement};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
#[cfg_attr(feature = "checkpoint", derive(serde::Serialize, serde::Deserialize))]
pub enum Outcome {
	Reaction = 1,
	Condensation = 2,
	Evaporation = 3,
	Deposition = 4,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "checkpoint", derive(serde::Serialize, serde::Deserialize))]
pub struct Recipe {
	pub outcome: Outcome,
	pub inputs: Vec<(usize, f32)>,
	pub outputs: Vec<(usize, f32)>,
	pub min_temp: f32,
	pub max_temp: f32,
	/// Maximum fraction of the limiting ingredient per reaction pass.
	pub fraction: f32,
	/// Signed joules released per unit of reaction extent.
	pub heat: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
	pub recipe: usize,
	pub outcome: Outcome,
	pub extent: f32,
	pub applied: f64,
	pub kelvin: f32,
}

#[derive(Default, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "checkpoint", derive(serde::Serialize, serde::Deserialize))]
pub struct Program {
	rules: Vec<Recipe>,
	by_input: BTreeMap<usize, Vec<usize>>,
}

impl Program {
	/// Compile before publication so a malformed declaration leaves the
	/// running program intact. Each reaction conserves mass, not mole count.
	pub fn compile(
		rules: Vec<Recipe>,
		gases: &[GasType],
		requirements: &mut Vec<Requirement>,
	) -> Result<Self, String> {
		let mut program = Self::default();
		let mut wakes = Vec::new();
		for (i, r) in rules.iter().enumerate() {
			if !r.min_temp.is_finite()
				|| !r.max_temp.is_finite()
				|| r.min_temp < 0.0
				|| r.max_temp < r.min_temp
				|| !(0.0 < r.fraction && r.fraction <= 1.0)
				|| !r.heat.is_finite()
				|| r.inputs.is_empty()
			{
				return Err(format!(
					"Invalid temperature, rate or reactants for rule {i}"
				));
			}
			let mass = |terms: &[(usize, f32)]| -> Result<f64, String> {
				let mut total = 0.0;
				for (j, &(id, n)) in terms.iter().enumerate() {
					let m = gases.get(id).map_or(0.0, |g| g.molar_mass);
					if !n.is_finite()
						|| n <= 0.0
						|| !m.is_finite()
						|| m <= 0.0
						|| terms[..j].iter().any(|(k, _)| *k == id)
					{
						return Err(format!("Invalid or duplicate substance {id} for rule {i}"));
					}
					total += f64::from(n) * f64::from(m);
				}
				Ok(total)
			};
			let consumed = mass(&r.inputs)?;
			let produced = mass(&r.outputs)?;
			if r.outcome == Outcome::Deposition {
				if r.inputs.len() != 1
					|| r.inputs[0].1 != 1.0
					|| !r.outputs.is_empty()
					|| r.heat != 0.0
				{
					return Err(format!(
						"A deposition must deliver one unchanged substance, rule {i}"
					));
				}
			} else if (consumed - produced).abs() > consumed * 1e-5
				|| r.outputs
					.iter()
					.any(|(id, _)| r.inputs.iter().any(|(k, _)| k == id))
			{
				return Err(format!("Unbalanced or cyclic products for rule {i}"));
			}
			let anchor = r.inputs.iter().map(|(id, _)| *id).max().unwrap();
			program.by_input.entry(anchor).or_default().push(i);
			wakes.push(Requirement {
				id: (requirements.len() + i) as u64,
				min_temp: Some(r.min_temp),
				max_temp: Some(r.max_temp),
				gases: r
					.inputs
					.iter()
					.map(|(id, _)| (*id, GAS_MIN_MOLES))
					.collect(),
				..Requirement::default()
			});
		}
		requirements.extend(wakes);
		program.rules = rules;
		Ok(program)
	}

	/// A pass considers only recipes with their anchor present on entry.
	/// Freshly formed droplets cannot settle twice in the same pass.
	pub fn apply(&self, mix: &mut Mixture, surface: bool) -> Vec<Event> {
		if mix.is_immutable() || self.rules.is_empty() {
			return Vec::new();
		}
		let mut candidates = Vec::new();
		for (id, n) in mix.iter_moles() {
			if n <= GAS_MIN_MOLES {
				continue;
			}
			if let Some(ids) = self.by_input.get(&id) {
				candidates.extend_from_slice(ids);
			}
		}
		candidates.sort_unstable();
		let mut events = Vec::new();
		let initial = mix.get_temperature();
		for i in candidates {
			let r = &self.rules[i];
			let deposit = r.outcome == Outcome::Deposition;
			if (deposit && !surface) || initial < r.min_temp || initial > r.max_temp {
				continue;
			}
			let limit = r
				.inputs
				.iter()
				.map(|(id, n)| mix.get_moles(*id) / n)
				.fold(f32::INFINITY, f32::min);
			if !limit.is_finite() || limit <= 0.0 {
				continue;
			}
			let mut extent = limit * r.fraction;
			if r.inputs
				.iter()
				.any(|(_, n)| (limit - extent) * n <= GAS_MIN_MOLES)
			{
				extent = limit;
			}
			if r.outputs.iter().any(|(_, n)| extent * n <= GAS_MIN_MOLES) {
				continue;
			}
			let before = f64::from(mix.thermal_energy());
			let kelvin = mix.get_temperature();
			let mut result = mix.clone();
			for &(id, n) in &r.inputs {
				result.set_moles(id, (mix.get_moles(id) - extent * n).max(0.0));
			}
			for &(id, n) in &r.outputs {
				let amount = mix.get_moles(id) + extent * n;
				if !amount.is_finite() {
					return events;
				}
				result.set_moles(id, amount);
			}
			// Deposition carries the removed gas's sensible heat to the
			// surface at its original temperature. Only the gas heat ledger
			// changes. A reaction redistributes heat among all products.
			if !deposit {
				let capacity = f64::from(result.heat_capacity());
				let energy = before + f64::from(extent) * f64::from(r.heat);
				let t = (energy / capacity) as f32;
				if !t.is_finite() || t < TCMB {
					continue;
				}
				result.set_temperature(t);
			}
			let applied = f64::from(result.thermal_energy()) - before;
			if !applied.is_finite() || result.same_state(mix) {
				continue;
			}
			*mix = result;
			events.push(Event {
				recipe: i,
				outcome: r.outcome,
				extent,
				applied,
				kelvin,
			});
		}
		events
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	fn gas() -> GasType {
		GasType {
			molar_mass: 0.032,
			..GasType::default()
		}
	}
	fn recipe() -> Recipe {
		Recipe {
			outcome: Outcome::Condensation,
			inputs: vec![(0, 1.0)],
			outputs: vec![(1, 1.0)],
			min_temp: 0.0,
			max_temp: 300.0,
			fraction: 1.0,
			heat: 20.0,
		}
	}
	#[test]
	fn phase_heat_and_deposition_follow_the_mass() {
		let deposit = Recipe {
			outcome: Outcome::Deposition,
			inputs: vec![(1, 1.0)],
			outputs: vec![],
			heat: 0.0,
			max_temp: 500.0,
			..recipe()
		};
		let mut wakes = vec![];
		let program =
			Program::compile(vec![recipe(), deposit], &[gas(), gas()], &mut wakes).unwrap();
		assert_eq!(wakes.len(), 2);
		let mut mix = Mixture::from_parts([3.0, 0.0], 280.0, 2500.0, false);
		let before = mix.thermal_energy();
		let events = program.apply(&mut mix, true);
		assert_eq!(events.len(), 1);
		assert_eq!(events[0].applied, 60.0);
		assert_eq!(mix.get_temperature(), 281.0);
		assert_eq!(mix.get_moles(1), 3.0);
		assert!(program.apply(&mut mix, false).is_empty());
		let drop = program.apply(&mut mix, true);
		assert_eq!(drop.len(), 1);
		assert_eq!(drop[0].extent, 3.0);
		assert_eq!(mix.total_moles(), 0.0);
		assert_eq!(f64::from(before) + events[0].applied + drop[0].applied, 0.0);
	}
	#[test]
	fn invalid_recipes_leave_registry_untouched() {
		let mut wakes = vec![];
		let bad = Recipe {
			outputs: vec![(1, 2.0)],
			..recipe()
		};
		assert!(Program::compile(vec![recipe(), bad], &[gas(), gas()], &mut wakes).is_err());
		assert!(wakes.is_empty());
	}
}
