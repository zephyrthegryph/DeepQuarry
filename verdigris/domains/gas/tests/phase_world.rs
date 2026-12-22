//! A registered condensable gas must wake a real worker on first exposure,
//! including a zone already at pressure equilibrium.
use vg_core::field::{FieldConfig, Geom};
use vg_core::grid::{Dir, GridDims};
use vg_core::world::{WorldBuilder, WorldConfig};
use vg_gas::cell::{GasCell, TurfGas, N};
use vg_gas::gas::Moles;
use vg_gas::gate::{self, GasType, Requirement};
use vg_gas::laws::{CellReactionReadyLaw, CellVisualChangeLaw, GasEvent};
use vg_gas::phase::{Outcome, Program, Recipe};

#[test]
fn dynamic_deposition_wakes_at_thermal_equilibrium_and_clears_when_heated() {
	gate::install_gases(vec![GasType::default(); N]);
	let id = gate::register_substance(
		GasType {
			id: "mist".into(),
			molar_mass: 0.075,
			visible: Some(1.0),
			..GasType::default()
		},
		30.0,
	)
	.unwrap();
	let mut gate = (*gate::current().unwrap()).clone();
	gate.reactions.push(Requirement {
		gases: vec![(0, 1.0), (1, 1.0)],
		..Requirement::default()
	});
	gate.phases = Program::compile(
		vec![Recipe {
			outcome: Outcome::Deposition,
			inputs: vec![(id, 1.0)],
			outputs: vec![],
			min_temp: 0.0,
			max_temp: 300.0,
			fraction: 0.25,
			heat: 0.0,
		}],
		&gate.gases,
		&mut gate.reactions,
	)
	.unwrap();
	gate::install(gate);
	for width in [2, 1] {
		let mut b = WorldBuilder::new(WorldConfig::default());
		let _grid = b.add_grid(GridDims::new(width, 1, 1).unwrap());
		let field = b.add_field::<TurfGas>(FieldConfig {
			dt: 0.5,
			max_substeps: 16,
		});
		let _ = b.add_law::<CellReactionReadyLaw>();
		let _ = b.add_law::<CellVisualChangeLaw>();
		let mut world = b.build().unwrap();
		let mut moles = Moles::new();
		moles[id] = 2.0;
		for temp in [295.0, 310.0] {
			for cell in 0..width {
				world
					.sim_mut()
					.port(field.geometry)
					.put(
						cell as u32,
						Geom {
							blocked: Dir::NONE,
							capacity: 2500.0,
							reservoir: false,
						},
					)
					.unwrap();
				world
					.sim_mut()
					.port(field.cells)
					.put(cell as u32, GasCell::new(&moles, temp))
					.unwrap();
			}
			world.step_blocking();
			let events: Vec<_> = world
				.drain_events()
				.decoded::<GasEvent>()
				.map(|(_, e)| e)
				.collect();
			assert_eq!(
				events
					.iter()
					.filter(|e| matches!(e, GasEvent::CellVisualChange { .. }))
					.count(),
				width as usize
			);
			let count = events
				.iter()
				.filter(|e| matches!(e, GasEvent::CellReactionReady { reaction: 1, .. }))
				.count();
			assert_eq!(
				count,
				if temp < 300.0 { width as usize } else { 0 },
				"{width} cells at {temp} K: {events:?}"
			);
			world.step_blocking();
			let idle = world.drain_events();
			assert_eq!(
				idle.decoded::<GasEvent>().count(),
				0,
				"unchanged mixture must settle"
			);
		}
	}
}
