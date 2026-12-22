//! Exercise one isolated registry. Its lifetime is this test process.
use std::mem::size_of;
use vg_core::cow::{ChunkLayout, CowStore};
use vg_core::field::{FieldConfig, FieldState, Geom};
use vg_core::grid::GridDims;
use vg_gas::cell::{GasCell, GasFlux, TurfGas, N, TRACE_FLOOR};
use vg_gas::gas::{Mixture, Moles};
use vg_gas::gate::{self, GasType};
use vg_gas::pipes::PipeGas;

fn gas(i: usize) -> GasType {
	GasType {
		id: format!("test-{i}").into(),
		molar_mass: 0.03,
		flags: if i > N { 4 } else { 0 },
		..Default::default()
	}
}

#[test]
fn custom_species_roundtrip_and_breach_accounting() {
	eprintln!(
		"inline moles={} flux={} turf={} pipe={} mixture={}",
		size_of::<Moles<f32>>(),
		size_of::<GasFlux>(),
		size_of::<GasCell>(),
		size_of::<PipeGas>(),
		size_of::<Mixture>()
	);
	assert!(size_of::<Moles<f32>>() <= 24);
	let dims = GridDims::new(4, 1, 1).unwrap();
	let mut field = FieldState::<TurfGas>::new(
		dims,
		FieldConfig {
			dt: 0.5,
			max_substeps: 16,
		},
	);
	gate::install_gases((0..N).map(gas).collect());
	let contaminants = gate::register_filter_with_flags(vec![], false, 4).unwrap();
	const LAST: usize = 4096;
	for i in N..=LAST {
		assert_eq!(gate::register_substance(gas(i), 19.0).unwrap(), i);
	}
	assert_eq!(gate::register_substance(gas(LAST), 19.0).unwrap(), LAST);
	assert!(gate::register_substance(gas(LAST), 20.0).is_err());
	assert!(gate::register_substance(gas(LAST + 1), f32::NAN).is_err());
	assert!(gate::filter_matches(contaminants, LAST));
	let mut mist = gas(LAST + 1);
	mist.flags |= gate::AEROSOL;
	let droplets = gate::register_substance(mist, 28.0).unwrap();
	let mut check = Mixture::new();
	check.volume = 2500.;
	check.set_temperature(300.);
	check.set_moles(0, 20.);
	let pressure = check.return_pressure();
	assert!(pressure > 0.);
	check.set_moles(droplets, 10.);
	assert_eq!(check.return_pressure(), pressure);
	assert_eq!(check.total_moles(), 30.);
	let mut contents = Moles::new();
	contents[0] = 20.;
	contents[droplets] = 10.;
	let mut room = GasCell::new(contents, 300.);
	room.refresh_in(2500.);
	assert!((room.partial_pressure(0) - pressure).abs() < 0.001);
	assert_eq!(room.partial_pressure(droplets), 0.);
	let pipe = PipeGas::from_amounts(&room.amounts(), 300.);
	assert!((pipe.pressure(2500.) - pressure).abs() < 0.001);
	assert_eq!(pipe.total(), 30.);
	assert!(gate::filter_matches(contaminants, droplets));
	// Optional gases use zero requirements. No sparse lane is allocated.
	let mut optional = gate::Gate::default();
	optional.reactions.push(gate::Requirement {
		gases: vec![(0, 1.0), (LAST, 0.0)],
		..Default::default()
	});
	let mut air = Moles::new();
	air[0] = 20.0;
	assert_eq!(optional.ready(&air, 1000.0, 300.0), Some(0));
	optional.reactions[0].gases[1].1 = 0.5;
	assert_eq!(optional.ready(&air, 1000.0, 300.0), None);
	let mask = gate::register_filter(vec![LAST, N, LAST], false).unwrap();
	assert_eq!((mask as f32) as u32, mask);
	assert_eq!(gate::register_filter(vec![N, LAST], false).unwrap(), mask);

	let mut sample = Mixture::new();
	sample.set_temperature(300.0);
	for i in [LAST, 1, N, 3, 0] {
		sample.set_moles(i, 30.0);
	}
	let copy = sample.clone();
	let mut selected = Mixture::new();
	sample.transfer_gases_to(1.0, &sample.selected_indices(mask), &mut selected);
	assert_eq!(
		sample.iter_moles().collect::<Vec<_>>(),
		[(0, 30.0), (1, 30.0), (3, 30.0)]
	);
	assert_eq!(
		selected.iter_moles().collect::<Vec<_>>(),
		[(N, 30.0), (LAST, 30.0)]
	);
	assert_eq!(copy.get_moles(LAST), 30.0);
	let c = GasCell::new(copy.moles_array(), 300.0);
	assert_eq!(c.trace_pressure(), c.partial_pressure(LAST));
	let mut changed = c.clone();
	changed.moles[LAST] = 0.0;
	changed.moles[LAST - 1] = 30.0;
	let (mut before_watch, mut after_watch) = ([0.; N + 4], [0.; N + 4]);
	c.composition_watch(&mut before_watch);
	changed.composition_watch(&mut after_watch);
	assert_eq!(before_watch[..N], after_watch[..N]);
	assert_ne!(before_watch[N..], after_watch[N..]);
	let pipe = PipeGas::from_amounts(&c.amounts(), c.temperature);
	assert_eq!(pipe.amounts(), c.amounts());

	let layout = ChunkLayout::spatial(dims);
	let mut cells = CowStore::new(layout);
	let mut geom = CowStore::new(layout);
	geom.set(0, Geom::reservoir(2500.0));
	geom.set(1, Geom::cell(2500.0));
	cells.set(1, c);
	// Cell 3 is isolated so its entire tiny sample reaches the trace sink.
	geom.set(3, Geom::cell(2500.0));
	let mut trace = Moles::new();
	trace[LAST] = TRACE_FLOOR * 0.5;
	cells.set(3, GasCell::new(trace, 300.0));
	let before = FieldState::<TurfGas>::totals(&cells, &geom);
	field.step(&mut cells, &geom, None);
	assert_eq!(field.stats().peak_bulk_hz, 60);
	assert!(field.stats().bulk_steps > 1);
	assert!(field.ledger()[LAST + 1] > 1.0);
	assert!(field.trace_losses()[LAST + 1] >= f64::from(TRACE_FLOOR * 0.5));
	assert!(field.trace_losses()[N] > 0.0);
	let empty = cells.get(3).unwrap();
	assert_eq!(empty.pressure, 0.0);
	assert_eq!(empty.energy, 0.0);
	assert!(empty.temperature.is_finite());
	for (slot, actual) in FieldState::<TurfGas>::totals(&cells, &geom)
		.iter()
		.enumerate()
	{
		let total = actual + field.ledger()[slot];
		assert!(
			(total - before[slot]).abs() < 2e-6 * before[slot].max(1.0),
			"slot {slot}: {total} vs {}",
			before[slot]
		);
	}
	gate::reset_custom();
	assert_eq!(gate::gas_count(), N);
	assert!(!gate::filter_matches(mask, LAST));
}

#[test]
fn sparse_tail_optical_and_fire_wakes_follow_heat() {
	use gate::{Fire, GasType, Gate, Requirement};
	let mut rules = Gate::default();
	rules.gases.resize(N + 2, GasType::default());
	rules.gases[0].fire = Fire::Oxidizer {
		temperature: 500.0,
		power: 1.0,
	};
	rules.gases[N + 1].fire = Fire::Fuel {
		temperature: 500.0,
		burn_rate: 1.0,
	};
	rules.gases[N + 1].visible = Some(0.1);
	rules.reactions.push(Requirement {
		min_fire: Some(0.2),
		..Default::default()
	});
	let mut sample = Moles::new();
	sample[0] = 20.0;
	sample[1] = 80.0;
	sample[N] = 1.0;
	assert_eq!(rules.vis_signature(&sample), 0);
	assert_eq!(rules.ready(&sample, 1.0, 1000.0), None);
	sample[N + 1] = 1.0;
	assert_ne!(rules.vis_signature(&sample), 0);
	assert_eq!(rules.ready(&sample, 1.0, 300.0), None);
	assert_eq!(rules.ready(&sample, 1.0, 1000.0), Some(0));
	sample[N + 1] = 0.0;
	sample.retain_positive(TRACE_FLOOR);
	assert_eq!(rules.ready(&sample, 1.0, 1000.0), None);
	assert_eq!(rules.vis_signature(&sample), 0);
}

#[test]
fn connected_networks_do_not_inherit_a_distant_breach_cadence() {
	let run = |breach: bool| {
		let dims = GridDims::new(320, 1, 1).unwrap();
		let mut field = FieldState::<TurfGas>::new(
			dims,
			FieldConfig {
				dt: 0.5,
				max_substeps: 16,
			},
		);
		let layout = ChunkLayout::spatial(dims);
		let mut cells = CowStore::new(layout);
		let mut geom = CowStore::new(layout);
		// Two pressure networks border one immutable vacuum reservoir.
		geom.set(1, Geom::reservoir(2500.0));
		if breach {
			cells.set(0, GasCell::new([120.0], 300.0));
			geom.set(0, Geom::cell(2500.0));
		}
		for i in 2..320 {
			geom.set(i, Geom::cell(2500.0));
			cells.set(i, GasCell::new([10.0 + (i % 3) as f32], 300.0));
		}
		field.step(&mut cells, &geom, None);
		assert_eq!(field.stats().peak_bulk_hz, if breach { 60 } else { 0 });
		(2..320).map(|i| cells.get(i).unwrap()).collect::<Vec<_>>()
	};
	assert_eq!(run(false), run(true));
}

#[test]
fn worker_uses_live_step_duration_and_preserves_backlog_in_seconds() {
	use vg_core::units::Seconds;
	use vg_core::world::{WorldBuilder, WorldConfig};
	let dims = GridDims::new(2, 1, 1).unwrap();
	let mut builder = WorldBuilder::new(WorldConfig {
		dt: Seconds(0.5),
		..Default::default()
	});
	builder.add_grid(dims);
	let field = builder.add_field::<TurfGas>(FieldConfig {
		dt: 0.5,
		max_substeps: 16,
	});
	let mut world = builder.build().unwrap();
	let layout = ChunkLayout::spatial(dims);
	let mut cells = CowStore::new(layout);
	let mut geom = CowStore::new(layout);
	for i in 0..2 {
		let value = GasCell::new([5.0 + i as f32 * 5.0], 300.0);
		let shape = Geom::cell(2500.0);
		world.sim_mut().port(field.geometry).put(i, shape).unwrap();
		world
			.sim_mut()
			.port(field.cells)
			.put(i, value.clone())
			.unwrap();
		cells.set(i, value);
		geom.set(i, shape);
	}
	let mut direct = FieldState::<TurfGas>::new(
		dims,
		FieldConfig {
			dt: 0.125,
			max_substeps: 16,
		},
	);
	assert!(world.set_dt(Seconds(0.125)));
	assert!(world.tick(Seconds(0.5)));
	world.checkpoint_barrier();
	for _ in 0..3 {
		assert!(world.tick(Seconds(0.0)));
		world.checkpoint_barrier();
	}
	assert!(!world.tick(Seconds(0.0)));
	for _ in 0..4 {
		direct.step(&mut cells, &geom, None);
	}
	for i in 0..2 {
		assert_eq!(world.read_cell(field, i), cells.get(i));
	}
}

#[test]
fn reservation_rebases_pending_writes_and_refuses_double_payment() {
	use vg_core::units::Seconds;
	use vg_core::world::{WorldBuilder, WorldConfig};
	use vg_gas::cell::GasCmd;
	let dims = GridDims::new(2, 1, 1).unwrap();
	let mut builder = WorldBuilder::new(WorldConfig {
		dt: Seconds(0.5),
		..Default::default()
	});
	let _ = builder.add_grid(dims);
	let field = builder.add_field::<TurfGas>(FieldConfig {
		dt: 0.5,
		max_substeps: 16,
	});
	let mut world = builder.build().unwrap();
	for i in 0..2 {
		world
			.sim_mut()
			.port(field.geometry)
			.put(i, Geom::cell(2500.0))
			.unwrap();
		world
			.sim_mut()
			.port(field.cells)
			.put(i, GasCell::new([if i == 0 { 100.0 } else { 0.0 }], 300.0))
			.unwrap();
	}
	let command = |n: f32| GasCmd::Delta(GasFlux::from_parts([n].into(), n * 6000.0));
	assert!(world.tick(Seconds(0.5)));
	// This command was written against the old pin during the worker step.
	world.submit_cell(field, 0, command(1.0)).unwrap();
	assert!(!world.reserve_cell(field, 0, command(-99.0)).unwrap());
	let current = world.read_cell(field, 0).unwrap().moles[0];
	assert!((40.0..65.0).contains(&current), "{current}");
	let seq = world.sim().port_ref(field.cells).last_seq();
	let contested = vec![(0, command(-35.0)), (1, command(70.0)), (0, command(-35.0))];
	assert!(!world.reserve_cells(field, contested).unwrap());
	assert_eq!(seq, world.sim().port_ref(field.cells).last_seq());
	assert!(world
		.reserve_cells(field, vec![(0, command(-2.0)), (1, command(2.0))])
		.unwrap());
	world.step_blocking();
	let total: f32 = (0..2)
		.map(|i| world.read_cell(field, i).unwrap().moles[0])
		.sum();
	assert!((total - 101.0).abs() < 0.001);
}
