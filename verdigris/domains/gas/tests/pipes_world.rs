//! End-to-end test of `vg-gas`'s pipe network over `vg_core::world::World`
//! (`rust_architecture.md` §8.5, step 5): topology, merge, a region<->
//! region device edge, and conservation, all `byondapi`-free
//! (`verdigris/ffi/src/pipes.rs`'s own binds only wrap this same
//! `NetworkHost<Pipes>`/`connect_entities` machinery in `ByondValue`
//! plumbing, which needs a live BYOND VM to test directly -- this is the
//! host-testable core the step 3/step 4 `tests/world.rs` files already
//! established the pattern for).

use vg_core::component::Ownership;
use vg_core::conservation::Tolerance;
use vg_core::world::{WorldBuilder, WorldConfig};
use vg_gas::device::{self, Cmp, Direction, Flow, Rate, Side, Target};
use vg_gas::pipes::{PipeGas, Pipes};

fn builder() -> WorldBuilder {
	let mut b = WorldBuilder::new(WorldConfig {
		check_conservation: true,
		..WorldConfig::default()
	});
	b.add_network::<Pipes>(Ownership::Main);
	b.conserve_network::<Pipes>();
	b.conserve("pipe_moles", Tolerance::default());
	b.conserve("pipe_energy", Tolerance::default());
	b
}

fn gas(oxygen: f64, temperature: f64) -> PipeGas {
	let mut g = PipeGas::default();
	g.moles[vg_gas::gas::ids::GAS_OXYGEN] = oxygen;
	g.energy = oxygen * 20.0 * temperature;
	g
}

#[test]
fn connecting_ports_merges_their_regions_and_conserves() {
	let b = builder();
	let mut world = b.build().expect("builds");

	let ports: Vec<_> = (0..4)
		.map(|_| world.entities_mut().bind().unwrap())
		.collect();
	for (i, &e) in ports.iter().enumerate() {
		world
			.edit_network::<Pipes>(move |host| {
				let _ = host.bind_node(e, 0, 0, 100.0);
				if i == 0 {
					let region = host.region_of(e).expect("just bound");
					let _ = host.set_payload(region, gas(30.0, 293.0));
				}
			})
			.unwrap();
	}
	world.commit_network::<Pipes>();

	let before_regions: std::collections::HashSet<_> = ports
		.iter()
		.map(|&p| world.network::<Pipes>().unwrap().region_of(p))
		.collect();
	assert_eq!(
		before_regions.len(),
		4,
		"every port starts in its own region"
	);

	for w in ports.windows(2) {
		let (a, b) = (w[0], w[1]);
		world
			.edit_network::<Pipes>(move |host| host.connect_entities(a, b).unwrap())
			.unwrap();
	}
	world.commit_network::<Pipes>();

	let after_regions: std::collections::HashSet<_> = ports
		.iter()
		.map(|&p| world.network::<Pipes>().unwrap().region_of(p))
		.collect();
	assert_eq!(
		after_regions.len(),
		1,
		"connecting every port merges them into one region"
	);

	let violations = world.violations();
	assert!(
		violations.is_empty(),
		"pipe_moles/pipe_energy conserved across the merge: {violations:?}"
	);
}

#[test]
fn a_device_edge_moves_gas_between_regions_and_conserves() {
	let b = builder();
	let mut world = b.build().expect("builds");

	let a = world.entities_mut().bind().unwrap();
	let bp = world.entities_mut().bind().unwrap();
	world
		.edit_network::<Pipes>(move |host| {
			let _ = host.bind_node(a, 0, 0, 1000.0);
			let _ = host.bind_node(bp, 0, 0, 1000.0);
			let region = host.region_of(a).expect("just bound");
			let _ = host.set_payload(region, gas(1000.0, 293.0));
		})
		.unwrap();
	world.commit_network::<Pipes>();

	let device_e = world.entities_mut().bind().unwrap();
	let flow = Flow {
		gases: 0,
		rate: Rate::Power(5000.0),
		direction: Direction::Forced,
		stop: Some(Target {
			side: Side::B,
			cmp: Cmp::AtLeast,
			kpa: 101.325,
		}),
		limit: None,
	}; // pump
	world
		.edit_network::<Pipes>(move |host| {
			let _ = host.bind_device(device_e, a, bp, 0, ()).unwrap();
		})
		.unwrap();

	let before = {
		let host = world.network::<Pipes>().unwrap();
		let ra = host.region_of(a).unwrap();
		let rb = host.region_of(bp).unwrap();
		host.payload(ra).unwrap().total() + host.payload(rb).unwrap().total()
	};

	// Step the device edge imperatively (`verdigris/ffi/src/pipes.rs`'s
	// `pipe_step_devices` shape, minus the `ByondValue` plumbing): resolve
	// both sides' regions, run the pure flow law, write the results back.
	for _ in 0..50 {
		let (ra, rb, vol_a, vol_b, mut pa, mut pb) = {
			let host = world.network::<Pipes>().unwrap();
			let ra = host.region_of(a).unwrap();
			let rb = host.region_of(bp).unwrap();
			let (ra_region, rb_region) = (
				host.network().region(ra).unwrap(),
				host.network().region(rb).unwrap(),
			);
			(
				ra,
				rb,
				*ra_region.summary(),
				*rb_region.summary(),
				ra_region.payload().clone(),
				rb_region.payload().clone(),
			)
		};
		let report = device::step(&flow, &mut pa, vol_a, &mut pb, vol_b, 1.0);
		if report.moles == 0.0 && report.power_w == 0.0 {
			break;
		}
		world
			.edit_network::<Pipes>(move |host| {
				let _ = host.set_payload(ra, pa);
				let _ = host.set_payload(rb, pb);
			})
			.unwrap();
	}

	let after = {
		let host = world.network::<Pipes>().unwrap();
		let ra = host.region_of(a).unwrap();
		let rb = host.region_of(bp).unwrap();
		let (pa, pb) = (host.payload(ra).unwrap(), host.payload(rb).unwrap());
		assert!(pb.total() > 0.0, "the pump moved gas into the empty region");
		pa.total() + pb.total()
	};
	assert!(
		(after - before).abs() < 1e-3,
		"conserves mass: {before} vs {after}"
	);
}

#[test]
fn the_pipe_device_law_steps_staged_jobs_when_the_world_steps() {
	use vg_gas::laws::{DeviceJob, DeviceJobs, DeviceSide, PipeDeviceStep};

	let mut b = builder();
	b.add_global(Ownership::Main, DeviceJobs::default());
	let _ = b.add_law::<PipeDeviceStep>();
	let mut world = b
		.build()
		.expect("builds: the law's global and phase are registered");

	let job = DeviceJob {
		entity: 1.0,
		flows: vec![Flow {
			gases: 0,
			rate: Rate::Volume(200.0),
			direction: Direction::Forced,
			stop: None,
			limit: None,
		}],
		valve_open: false,
		a: 0,
		b: 1,
		moles: 0.0,
		power_w: 0.0,
		target_reached: false,
		settled: true,
	};
	let sides = vec![
		DeviceSide {
			gas: gas(500.0, 293.0),
			volume: 1000.0,
			touched: false,
		},
		DeviceSide {
			gas: PipeGas::default(),
			volume: 1000.0,
			touched: false,
		},
	];
	let total_before: f64 = sides.iter().map(|s| s.gas.total()).sum();
	world
		.set_global(DeviceJobs {
			sides,
			jobs: vec![job],
			budgets: vec![],
		})
		.unwrap();
	world.step_blocking();
	world.step_blocking();

	let done = world.global::<DeviceJobs>().unwrap().clone();
	assert_eq!(done.jobs.len(), 1);
	assert!(
		done.jobs[0].moved(),
		"two steps moved gas: {:?}",
		done.jobs[0].moles
	);
	assert!(done.sides[1].gas.total() > 0.0, "it landed on side b");
	let total_after: f64 = done.sides.iter().map(|s| s.gas.total()).sum();
	assert!(
		(total_after - total_before).abs() < 1e-3,
		"the pair conserves gas"
	);
	assert!(world.violations().is_empty(), "{:?}", world.violations());
}

#[test]
fn custom_gases_keep_their_identity_and_energy_through_a_runtime_filter() {
	use vg_gas::gate::{self, GasType};
	gate::install_gases(vec![GasType::default(); vg_gas::cell::N]);
	let contaminants = gate::register_filter_with_flags(Vec::new(), false, 16).unwrap();
	for i in 0..64 {
		let gas = GasType {
			id: format!("sample.{i}").into(),
			flags: if i == 63 { 16 } else { 0 },
			molar_mass: 0.05,
			..GasType::default()
		};
		gate::register_substance(gas, 80.0).unwrap();
	}
	let last = gate::gas_count() - 1;
	let mut input = gas(5.0, 300.0);
	input.moles[last] = 4.0;
	input.moles[last - 1] = 2.0;
	input.energy += 6.0 * 80.0 * 300.0;
	let before = input.energy;
	assert_eq!(input.masked_total(contaminants), 4.0);
	let filter = gate::register_filter(vec![last - 1], true).unwrap();
	assert_eq!(input.masked_total(filter), 9.0);
	let mut output = PipeGas::default();
	input.transfer_masked(&mut output, contaminants, 3.0);
	assert_eq!(input.temperature_now(), 300.0);
	assert_eq!(output.temperature_now(), 300.0);
	assert_eq!(input.energy + output.energy, before);
	assert_eq!(output.moles[last], 3.0);
	assert_eq!(input.moles[last - 1], 2.0);
	assert_eq!(
		PipeGas::from_amounts(&output.amounts(), 300.0).moles[last],
		3.0
	);
}
