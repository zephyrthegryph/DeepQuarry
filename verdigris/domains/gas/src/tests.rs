//! Turf gas on the shared `vg_core::world::World`: the `TurfGas` field and
//! gas's laws registered the way `vg-ffi` registers them, stepped by the
//! world's own driver.
//!
//! Totals are `f64` sums of every gas and the energy over the field's cells
//! (pinned view) and its reservoir ledger. Cells are `f32`, so each check
//! allows a small relative error.

use proptest::prelude::*;
use vg_core::field::{FieldConfig, FieldKey, FieldState, Geom};
use vg_core::grid::{BlockKind, Dir, GridDims};
use vg_core::units::Seconds;
use vg_core::world::{World, WorldBuilder, WorldConfig};

use crate::cell::{GasCell, GasCmd, TurfGas, N, Q};
use crate::gas::ids::{GAS_NITROGEN, GAS_OXYGEN, GAS_PLASMA};
use crate::laws::{CellReactionReadyLaw, CellVisualChangeLaw, GasEvent, SpacewindLaw};

const X: u32 = 20;
const Y: u32 = 20;

/// A world holding only turf gas, as `vg-ffi` registers it.
struct Rig {
	w: World,
	key: FieldKey<TurfGas>,
}

impl Rig {
	fn new(x: u32, y: u32) -> Self {
		let mut b = WorldBuilder::new(WorldConfig {
			dt: Seconds(0.5),
			..WorldConfig::default()
		});
		b.add_grid(GridDims::new(x, y, 1).expect("fits"));
		let key = b.add_field::<TurfGas>(FieldConfig {
			dt: 0.5,
			max_substeps: 16,
		});
		b.watch_field(key);
		let _ = b.add_law::<CellReactionReadyLaw>();
		let _ = b.add_law::<CellVisualChangeLaw>();
		let _ = b.add_law::<SpacewindLaw>();
		Self {
			w: b.build().expect("world builds"),
			key,
		}
	}

	fn register(&mut self, cell: u32, mut value: GasCell, reservoir: bool, mask: u8) {
		value.refresh_in(2500.0);
		let _ = self.w.sim_mut().port(self.key.cells).put(cell, value);
		let geom = Geom {
			capacity: 2500.0,
			blocked: Dir::NONE,
			reservoir,
		};
		let _ = self.w.sim_mut().port(self.key.geometry).put(cell, geom);
		let _ = self
			.w
			.edit_grid(|g| g.set_blocked(BlockKind::Air, cell, Dir(mask)));
	}

	fn read(&self, cell: u32) -> Option<GasCell> {
		self.w.read_cell(self.key, cell)
	}

	fn run(&mut self, frames: u32) {
		for _ in 0..frames {
			self.w.step_blocking();
		}
	}

	/// Every cell's gas and energy (pinned) plus what flowed into
	/// reservoirs.
	fn totals(&mut self) -> [f64; Q] {
		self.w.settle();
		let cells = self.w.sim().port_ref(self.key.cells).pinned();
		let geom = self.w.sim().port_ref(self.key.geometry).pinned();
		let sums = FieldState::<TurfGas>::totals(cells.store(), geom.store());
		let state = self.key.state;
		let ledger = self
			.w
			.sim_mut()
			.with_idle_world(|res| res.get(state).ledger().to_vec())
			.expect("idle");
		let mut out = [0.0; Q];
		for (i, o) in out.iter_mut().enumerate() {
			*o = sums[i] + ledger[i];
		}
		out
	}

	fn active_chunks(&mut self) -> u32 {
		let state = self.key.state;
		self.w
			.sim_mut()
			.with_idle_world(|res| res.get(state).stats().active_chunks)
			.expect("idle")
	}
}

fn air(scale: f32, t: f32) -> GasCell {
	let mut m = [0.0; N];
	m[GAS_OXYGEN] = 21.8 * scale;
	m[GAS_NITROGEN] = 82.1 * scale;
	GasCell::new(m, t)
}

fn cell(x: u32, y: u32) -> u32 {
	y * X + x
}

/// A room with random walls, doors and gas, and the map's border as space
/// reservoirs when `space` is set.
fn build(r: &mut Rig, seed: u64, space: bool) {
	let mut rng = seed | 1;
	let mut next = || {
		rng ^= rng << 13;
		rng ^= rng >> 7;
		rng ^= rng << 17;
		rng
	};
	for y in 0..Y {
		for x in 0..X {
			let c = cell(x, y);
			if x == 0 || y == 0 || x == X - 1 || y == Y - 1 {
				if space {
					let v = GasCell::default();
					r.register(c, v, true, 0);
				}
				continue;
			}
			let n = next();
			if n % 11 == 0 {
				continue; // a wall: not in the field
			}
			let t = 150.0 + (n >> 20) as f32 % 400.0;
			let mut v = air((n % 1000) as f32 / 250.0, t);
			if n % 7 == 0 {
				v.moles[GAS_PLASMA] = 5.0;
				v = GasCell::new(v.moles, t);
			}
			// Some faces blocked (doors, windows).
			let mask = if n % 5 == 0 { 1 << (n % 4) } else { 0 };
			r.register(c, v, false, mask as u8);
		}
	}
}

fn close(a: &[f64; Q], b: &[f64; Q], rel: f64) -> Result<(), String> {
	for i in 0..Q {
		let scale = a[i].abs().max(b[i].abs()).max(1.0);
		if (a[i] - b[i]).abs() > rel * scale {
			return Err(format!(
				"quantity {i}: {} vs {} (diff {})",
				a[i],
				b[i],
				a[i] - b[i]
			));
		}
	}
	Ok(())
}

#[test]
fn ship_port_exposed_to_space_obeys_door_masks_and_leaves_berth_sealed() {
	use vg_core::grid::Face;
	let mut r = Rig::new(32, 32);
	let hatch = 16 + 32 * 16;
	let bay = hatch - 1;
	r.register(hatch, air(1.0, 300.0), false, Dir::WEST.0);
	r.register(bay, air(0.1, 200.0), false, 0);
	assert!(r.w.edit_grid(|g| g.set_ports_with_exposure(7, &[(hatch, Face::West, None)], true)).unwrap());
	let moles = |r: &Rig, i| r.read(i).unwrap().total_moles();
	let original = moles(&r, hatch);
	let ambient = moles(&r, bay);
	r.run(3);
	let before = r.totals();
	assert_eq!(moles(&r, hatch), original);
	r.w.edit_grid(|g| g.set_blocked(BlockKind::Air, hatch, Dir::NONE)).unwrap();
	r.run(3);
	let vented = moles(&r, hatch);
	assert!(vented < original);
	assert_eq!(moles(&r, bay), ambient);
	r.w.edit_grid(|g| g.set_blocked(BlockKind::Air, hatch, Dir::WEST)).unwrap();
	r.run(3);
	assert_eq!(moles(&r, hatch), vented);
	close(&before, &r.totals(), 1e-4).unwrap();
}

#[test]
fn ship_port_moves_gas_between_remote_chunks_and_seals_on_departure() {
	use vg_core::grid::Face;
	let mut r = Rig::new(64, 64);
	let hatch = 2 + 64 * 3;
	let bay = hatch + 64;
	let dock = 54 + 64 * 55;
	let vacuum = dock - 64;
	let side = 2 + 64 * 15;
	// Same column, different edge: a strip collision must not deliver either flux twice.
	for cell in [hatch, side] {
		r.register(cell, air(1.0, 300.0), false, 0);
	}
	for cell in [bay, vacuum, dock, side + 64] {
		r.register(cell, air(0.1, 200.0), false, 0);
	}
	let link = |r: &mut Rig, peer| {
		assert!(r.w.edit_grid(|g| g.set_ports(7, &[(hatch, Face::North, peer)])).unwrap());
	};
	link(&mut r, None);
	r.run(3);
	let before = r.totals();
	let moles = |r: &Rig, i| r.read(i).unwrap().total_moles();
	let original = moles(&r, hatch);
	let ambient = moles(&r, bay);
	assert!(moles(&r, side) < original);
	link(&mut r, Some(dock));
	r.w.edit_grid(|g| g.set_blocked(BlockKind::Air, dock, Dir::SOUTH)).unwrap();
	r.run(3);
	assert_eq!(moles(&r, hatch), original);
	r.w.edit_grid(|g| g.set_blocked(BlockKind::Air, dock, Dir::NONE)).unwrap();
	r.run(3);
	assert!(moles(&r, hatch) < original);
	assert!(moles(&r, dock) > ambient);
	assert_eq!(moles(&r, bay), ambient);
	assert_eq!(moles(&r, vacuum), ambient);
	link(&mut r, None);
	let stopped = moles(&r, hatch);
	r.run(3);
	assert_eq!(moles(&r, hatch), stopped);
	assert!(r.w.edit_grid(|g| g.set_ports(7, &[])).unwrap());
	r.run(3);
	assert!(moles(&r, bay) > ambient);
	close(&before, &r.totals(), 1e-4).unwrap();
}

/// A ship's local north docked on a station's local west: the pair names
/// both faces. Sealed on the station's west face there is no exchange (its
/// south, the face an index-space opposite would read, does not seal it);
/// open, gas crosses and the displaced backing cells stay out of it; after
/// the connection is removed (exactly once) no flow remains.
#[test]
fn rotated_dock_north_to_west_exchanges_gas_seals_and_leaves_no_residual_flow() {
	use vg_core::grid::{Endpoint, Face, FaceLink};
	let mut r = Rig::new(64, 64);
	let hatch = 5 + 64 * 5;
	let ship_backing = hatch + 64; // north of the hatch in stored space
	let dock = 40 + 64 * 44;
	let station_backing = dock - 1; // west of the dock
	// Each backing cell matches its neighbour, so nothing flows undocked.
	r.register(hatch, air(1.0, 300.0), false, 0);
	r.register(ship_backing, air(1.0, 300.0), false, 0);
	r.register(dock, air(0.1, 200.0), false, Dir::WEST.0);
	r.register(station_backing, air(0.1, 200.0), false, 0);
	let moles = |r: &Rig, i| r.read(i).unwrap().total_moles();
	r.run(3);
	let before = r.totals();
	let (original, ambient) = (moles(&r, hatch), moles(&r, dock));
	let backing = (moles(&r, ship_backing), moles(&r, station_backing));
	let end = |cell, face| Endpoint {
		cell,
		face,
		generation: 2,
	};
	let link = FaceLink {
		near: end(hatch, Face::North),
		far: Some(end(dock, Face::West)),
	};
	let revision = r
		.w
		.edit_grid(|g| g.set_connection(11, &[link], false))
		.unwrap()
		.unwrap();
	r.run(3);
	assert_eq!(moles(&r, hatch), original, "sealed on the station's west face");
	assert_eq!(moles(&r, dock), ambient, "sealed on the station's west face");
	r.w.edit_grid(|g| g.set_blocked(BlockKind::Air, dock, Dir::SOUTH)).unwrap();
	r.run(3);
	assert!(moles(&r, hatch) < original, "open: the hatch gives gas");
	assert!(moles(&r, dock) > ambient, "open: the dock receives it");
	assert_eq!(
		(moles(&r, ship_backing), moles(&r, station_backing)),
		backing,
		"displaced backing neighbours stay sealed"
	);
	assert!(r.w.edit_grid(|g| g.clear_connection(11, revision)).unwrap());
	assert!(!r.w.edit_grid(|g| g.clear_connection(11, revision)).unwrap(), "removed once");
	// Each side is back on its own backing cell: whatever settles there, no
	// gas crosses between the ship pair and the station pair any more.
	let pair = |r: &Rig, a, b| f64::from(moles(r, a)) + f64::from(moles(r, b));
	let ship = pair(&r, hatch, ship_backing);
	let station = pair(&r, dock, station_backing);
	r.run(4);
	assert!((pair(&r, hatch, ship_backing) - ship).abs() < 1e-4 * ship, "no residual flow after departure");
	assert!(
		(pair(&r, dock, station_backing) - station).abs() < 1e-4 * station,
		"no residual flow after departure"
	);
	close(&before, &r.totals(), 1e-4).unwrap();
}

/// A docked pipe line is one explicit edge between the two lines' end ports
/// (`NetworkHost::pair`), independent of any door: the two regions merge,
/// and undocking removes the edge exactly once and splits the region back by
/// volume, so the station line keeps a measured share (its volume over the
/// whole) and moles and energy are conserved; no flow remains afterwards.
#[test]
fn a_docked_pipe_pair_transfers_a_measured_amount_and_splits_back_conserved() {
	use crate::pipes::{PipeGas, Pipes};
	use vg_core::component::Ownership;
	use vg_core::conservation::Tolerance;
	const DOCK: u32 = 5;
	let mut b = WorldBuilder::new(WorldConfig {
		check_conservation: true,
		..WorldConfig::default()
	});
	b.add_network::<Pipes>(Ownership::Main);
	b.conserve_network::<Pipes>();
	b.conserve("pipe_moles", Tolerance::default());
	b.conserve("pipe_energy", Tolerance::default());
	let mut w = b.build().expect("world builds");
	let [s1, s2, t1] = [0; 3].map(|_| w.entities_mut().bind().unwrap());
	let mut full = PipeGas::default();
	full.moles[GAS_OXYGEN] = 40.0;
	full.energy = 40.0 * 20.0 * 300.0;
	let energy = full.energy;
	w.edit_network::<Pipes>(move |host| {
		host.bind_node(s1, 0, 0, 70.0).unwrap();
		host.bind_node(s2, 0, 0, 30.0).unwrap();
		host.bind_node(t1, 0, 0, 100.0).unwrap();
		host.connect_entities(s1, s2).unwrap();
	})
	.unwrap();
	w.commit_network::<Pipes>();
	w.edit_network::<Pipes>(move |host| {
		let r = host.region_of(s1).unwrap();
		host.set_payload(r, full).unwrap();
	})
	.unwrap();
	let gas_of = |w: &World, e| {
		let host = w.network::<Pipes>().unwrap();
		host.payload(host.region_of(e).unwrap()).cloned().unwrap()
	};
	let region = |w: &World, e| w.network::<Pipes>().unwrap().region_of(e);
	w.edit_network::<Pipes>(move |host| {
		assert!(host.pair(DOCK, s2, t1).is_some());
	})
	.unwrap();
	w.commit_network::<Pipes>();
	assert_eq!(region(&w, s1), region(&w, t1), "docked: one line");
	assert!((gas_of(&w, t1).total() - 40.0).abs() < 1e-9);
	let removed = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
	for _ in 0..2 {
		let out = std::sync::Arc::clone(&removed);
		w.edit_network::<Pipes>(move |host| {
			out.fetch_add(host.unpair_owner(DOCK), std::sync::atomic::Ordering::Relaxed);
		})
		.unwrap();
	}
	assert_eq!(removed.load(std::sync::atomic::Ordering::Relaxed), 1, "undocked exactly once");
	w.commit_network::<Pipes>();
	assert_ne!(region(&w, s1), region(&w, t1), "undocked: split back");
	let (ship, station) = (gas_of(&w, s1), gas_of(&w, t1));
	assert!((station.total() - 20.0).abs() < 1e-9, "the station keeps 100 L of 200 L: {}", station.total());
	assert!((ship.total() + station.total() - 40.0).abs() < 1e-9);
	assert!((ship.energy + station.energy - energy).abs() < 1e-6 * energy);
	w.commit_network::<Pipes>();
	assert!((gas_of(&w, t1).total() - 20.0).abs() < 1e-9, "no residual flow");
	assert!(w.violations().is_empty(), "{:?}", w.violations());
}

#[test]
fn the_field_conserves_gas_and_energy_including_space() {
	let mut r = Rig::new(X, Y);
	build(&mut r, 99, true);
	r.run(1);
	let before = r.totals();
	r.run(40);
	let after = r.totals();
	close(&before, &after, 1e-4).unwrap();
	let state = r.key.state;
	let ledger =
		r.w.sim_mut()
			.with_idle_world(|res| res.get(state).ledger().to_vec())
			.unwrap();
	assert!(ledger[GAS_OXYGEN] > 0.0, "space took nothing: {ledger:?}");
}

#[test]
fn a_breach_drains_a_room_and_settles() {
	let mut r = Rig::new(X, Y);
	build(&mut r, 7, true);
	let probe = cell(X / 2, Y / 2);
	let start = r.read(probe).unwrap_or_default();
	r.run(200);
	let end = r.read(probe).unwrap_or_default();
	assert!(
		end.total_moles() < start.total_moles() * 0.05 || start.total_moles() == 0.0,
		"{} -> {}",
		start.total_moles(),
		end.total_moles()
	);
}

proptest! {
	#![proptest_config(ProptestConfig::with_cases(
		std::env::var("PROPTEST_CASES").ok().and_then(|v| v.parse().ok()).unwrap_or(16)
	))]

	#[test]
	fn field_conserves_for_any_layout(seed in 1u64..u64::MAX, frames in 1u32..30) {
		let mut r = Rig::new(X, Y);
		build(&mut r, seed, seed % 2 == 0);
		r.run(1);
		let before = r.totals();
		r.run(frames);
		let after = r.totals();
		prop_assert!(close(&before, &after, 1e-4).is_ok(), "{:?}", close(&before, &after, 1e-4));
	}

}

#[test]
fn visual_and_reaction_events_are_typed_events() {
	let mut gate = crate::gate::Gate::default();
	gate.gases = vec![crate::gate::GasType::default(); crate::cell::N];
	gate.gases[GAS_PLASMA].visible = Some(0.25);
	gate.reactions.push(crate::gate::Requirement {
		min_temp: Some(500.0),
		gases: vec![(GAS_PLASMA, 1.0)],
		..Default::default()
	});
	crate::gate::install(gate);
	let mut r = Rig::new(X, Y);
	for y in 1..Y - 1 {
		for x in 1..X - 1 {
			r.register(cell(x, y), air(1.0, 293.15), false, 0);
		}
	}
	r.run(3);
	let _ = r.w.drain_events();
	let (a, b) = (cell(5, 5), cell(6, 5));
	let mut d = [0.0; Q];
	d[GAS_PLASMA] = 100.0;
	d[N] = 100.0 * 200.0 * 600.0;
	let _ = r.w.submit_cell(r.key, a, GasCmd::Delta(d.into()));
	r.run(4);
	let events: Vec<GasEvent> =
		r.w.drain_events()
			.decoded::<GasEvent>()
			.map(|(_, e)| e)
			.collect();
	assert!(
		events
			.iter()
			.any(|e| matches!(e, GasEvent::CellVisualChange { cell, .. } if *cell == b)),
		"no CellVisualChange for b: {events:?}"
	);
	assert!(
		events
			.iter()
			.any(|e| matches!(e, GasEvent::CellReactionReady { cell, reaction: 0 } if *cell == a)),
		"no CellReactionReady(0) for a: {events:?}"
	);
}

/// Pins the activity invariants `FieldState` gives every field, for gas: a
/// settled room sleeps, a nudge wakes only nearby chunks (not the whole
/// map), a distant cell is untouched, and the field re-settles.
#[test]
fn nudging_one_cell_wakes_only_its_neighbourhood_and_settles_again() {
	const SIZE: u32 = 48; // several CHUNK_EDGE=16 chunks per axis
	let mut r = Rig::new(SIZE, SIZE);
	let idx = |x: u32, y: u32| y * SIZE + x;
	for y in 0..SIZE {
		for x in 0..SIZE {
			r.register(idx(x, y), air(1.0, 293.15), false, 0);
		}
	}
	r.run(20);
	assert_eq!(r.active_chunks(), 0, "a uniform room should settle");
	let far = idx(SIZE - 2, SIZE - 2);
	let before_far = r.read(far).unwrap();

	let mut d = [0.0; Q];
	d[N] = 200.0;
	let _ = r.w.submit_cell(r.key, idx(2, 2), GasCmd::Delta(d.into()));
	r.run(1);
	let awake = r.active_chunks();
	let total = SIZE.div_ceil(16) * SIZE.div_ceil(16);
	assert!(
		awake > 0 && awake < total,
		"only a neighbourhood should wake: {awake} of {total}"
	);
	r.run(60);
	assert_eq!(r.active_chunks(), 0, "it settles again");
	assert_eq!(
		before_far,
		r.read(far).unwrap(),
		"the far cell was never part of the disturbance"
	);
}

#[test]
fn a_planet_cell_relaxes_back_to_its_atmosphere() {
	crate::planet::reset_for_test();
	let mut r = Rig::new(4, 4);
	let base = air(1.0, 293.15);
	let id = crate::planet::planet_id("test_planet_rig", base.clone());
	let mut v = base.clone();
	v.planet = id;
	r.register(5, v, true, 0);
	r.register(6, air(1.0, 293.15), false, 0);
	r.run(2);
	let mut d = [0.0; Q];
	d[GAS_OXYGEN] = -10.0;
	let _ = r.w.submit_cell(r.key, 5, GasCmd::Delta(d.into()));
	r.run(1);
	assert!(r.read(5).unwrap().moles[GAS_OXYGEN] < base.moles[GAS_OXYGEN] - 1.0);
	r.run(60);
	let end = r.read(5).unwrap();
	assert!(
		(end.moles[GAS_OXYGEN] - base.moles[GAS_OXYGEN]).abs() < 0.1,
		"{end:?}"
	);
}

/// DM's writes are field commands with absolute amounts: whatever they
/// add, the field's totals gain exactly that, frames later.
#[test]
fn dm_deltas_conserve() {
	let mut r = Rig::new(X, Y);
	build(&mut r, 3, false);
	r.run(1);
	let mut expected = r.totals();
	for i in 0..120u32 {
		let c = cell(1 + i * 5 % (X - 2), 1 + i * 3 % (Y - 2));
		let Some(v) = r.read(c) else { continue };
		let mut d = [0.0f32; Q];
		d[GAS_PLASMA] = (i % 17) as f32 + 1.0;
		d[GAS_OXYGEN] = -(v.moles[GAS_OXYGEN] * 0.1);
		d[N] = 1000.0;
		if r.w
			.sim()
			.port_ref(r.key.geometry)
			.read(c)
			.unwrap_or_default()
			.is_node()
			&& r.w.submit_cell(r.key, c, GasCmd::Delta(d.into())).is_ok()
		{
			for (e, v) in expected.iter_mut().zip(d) {
				*e += f64::from(v);
			}
		}
		if i % 3 == 0 {
			r.run(1);
		}
	}
	r.run(3);
	close(&expected, &r.totals(), 1e-4).unwrap();
}

/// A closed room cooled at one cell (a cold machine or pipe loop on its floor) drifts toward the cold cell without ringing: the pressure
/// differences stay small, so the bulk flow below the stiffness threshold must stay stable at the sub-steps diffusion alone chooses. It once
/// overshot, grew until a difference crossed the threshold, then snapped back: every few frames a reading swung 20% around the room's
/// pressure (station_alarm_component_is_sealed's Telecomms Control Room read 93 kPa of a 101 kPa room).
#[test]
fn a_slowly_cooled_room_does_not_ring() {
	const SIZE: u32 = 8;
	let mut r = Rig::new(SIZE, SIZE);
	let idx = |x: u32, y: u32| y * SIZE + x;
	for y in 0..SIZE {
		for x in 0..SIZE {
			let edge = x == 0 || y == 0 || x == SIZE - 1 || y == SIZE - 1;
			r.register(
				idx(x, y),
				air(1.0, 293.15),
				false,
				if edge { 0b1111 } else { 0 },
			);
		}
	}
	r.run(4);
	let p = |r: &Rig, c: u32| {
		let cell = r.read(c).unwrap();
		cell.pressure_in(2500.0)
	};
	let room = p(&r, idx(4, 4));
	for frame in 0..60 {
		let mut d = [0.0; Q];
		d[N] = -4000.0; // about 0.04 K per frame out of one cell
		let _ = r.w.submit_cell(r.key, idx(2, 2), GasCmd::Delta(d.into()));
		r.run(1);
		for y in 1..SIZE - 1 {
			for x in 1..SIZE - 1 {
				let now = p(&r, idx(x, y));
				assert!(
					(now - room).abs() < 2.0,
					"frame {frame}: cell ({x},{y}) reads {now} kPa in a {room} kPa room being cooled by a fraction of a kelvin"
				);
			}
		}
	}
}

/// A sealed room with one open face to space: how many frames until its far corner falls to half and to a tenth of its moles, and the sub-steps
/// the field takes meanwhile. The bulk flow's stability scheme must not slow a breach (the test bounds the frames and prints both counts).
#[test]
fn a_one_face_breach_decompresses_promptly() {
	const SIZE: u32 = 12;
	let mut r = Rig::new(SIZE, SIZE);
	let idx = |x: u32, y: u32| y * SIZE + x;
	for y in 0..SIZE {
		for x in 0..SIZE {
			let wall = x == 0 || y == 0 || x == SIZE - 1 || y == SIZE - 1;
			if wall && !(x == 0 && y == SIZE / 2) {
				continue;
			}
			if x == 0 {
				let v = GasCell::default();
				r.register(idx(x, y), v, true, 0);
			} else {
				r.register(idx(x, y), air(1.0, 293.15), false, 0);
			}
		}
	}
	let probe = idx(SIZE - 2, 1);
	let start = r.read(probe).unwrap().total_moles();
	let (mut half, mut tenth, mut max_sub) = (None, None, 0);
	r.run(1);
	let before = r.totals();
	for frame in 1..=400u32 {
		r.run(1);
		let state = r.key.state;
		let sub =
			r.w.sim_mut()
				.with_idle_world(|res| res.get(state).stats().substeps)
				.unwrap();
		max_sub = max_sub.max(sub);
		let n = r.read(probe).unwrap().total_moles();
		if half.is_none() && n < start * 0.5 {
			half = Some(frame);
		}
		if tenth.is_none() && n < start * 0.1 {
			tenth = Some(frame);
			break;
		}
	}
	let after = r.totals();
	close(&before, &after, 1e-4).unwrap();
	eprintln!(
		"one-face breach: half at {half:?}, tenth at {tenth:?} frames, max substeps {max_sub}"
	);
	assert!(
		tenth.is_some_and(|f| f <= 400),
		"the room did not decompress: half {half:?} tenth {tenth:?}"
	);
}

/// A small gap levels promptly and without ringing: a room whose two halves differ by 1 kPa. Prints the frames until every cell is within
/// 0.2 kPa of the mean (edges sleep near 0.05 mol) and the sub-steps used; the pressure never crosses the mean by more than the remaining gap (no overshoot).
#[test]
fn a_one_kpa_gap_levels_without_ringing() {
	const SIZE: u32 = 10;
	let mut r = Rig::new(SIZE, SIZE);
	let idx = |x: u32, y: u32| y * SIZE + x;
	let one_kpa = 1.0 / 101.325;
	for y in 0..SIZE {
		for x in 0..SIZE {
			let edge = x == 0 || y == 0 || x == SIZE - 1 || y == SIZE - 1;
			r.register(
				idx(x, y),
				air(if x < SIZE / 2 { 1.0 + one_kpa } else { 1.0 }, 293.15),
				false,
				if edge { 0b1111 } else { 0 },
			);
		}
	}
	let p = |r: &Rig, c: u32| r.read(c).unwrap().pressure_in(2500.0);
	r.run(1);
	let before = r.totals();
	let (mut levelled, mut max_sub) = (None, 0);
	let state = r.key.state;
	for frame in 1..=200u32 {
		r.run(1);
		max_sub = max_sub.max(
			r.w.sim_mut()
				.with_idle_world(|res| res.get(state).stats().substeps)
				.unwrap(),
		);
		let ps: Vec<f32> = (1..SIZE - 1)
			.flat_map(|y| (1..SIZE - 1).map(move |x| (x, y)))
			.map(|(x, y)| p(&r, idx(x, y)))
			.collect();
		let mean = ps.iter().sum::<f32>() / ps.len() as f32;
		let worst = ps.iter().map(|v| (v - mean).abs()).fold(0.0f32, f32::max);
		assert!(
			worst <= 1.05,
			"frame {frame}: a cell is {worst} kPa off the mean (overshoot)"
		);
		if levelled.is_none() && worst < 0.2 {
			levelled = Some(frame);
		}
	}
	close(&before, &r.totals(), 1e-4).unwrap();
	eprintln!("1 kPa gap: levelled at {levelled:?} frames, max substeps {max_sub}");
	assert!(levelled.is_some(), "the gap never levelled");
}

/// Memory soak (ignored; run by hand with --ignored): a breach room and a pumped pair stepped for many frames. The process's working set
/// is sampled from outside; it must stay flat (no per-step growth in the implicit solve's scratch).
#[test]
#[ignore]
fn soak_implicit_bulk_memory() {
	const SIZE: u32 = 48;
	let mut r = Rig::new(SIZE, SIZE);
	let idx = |x: u32, y: u32| y * SIZE + x;
	for y in 0..SIZE {
		for x in 0..SIZE {
			let wall = x == 0 || y == 0 || x == SIZE - 1 || y == SIZE - 1;
			if wall && !(x == 0 && y == SIZE / 2) {
				continue;
			}
			if x == 0 {
				let v = GasCell::default();
				r.register(idx(x, y), v, true, 0);
			} else {
				r.register(idx(x, y), air(1.0, 293.15), false, 0);
			}
		}
	}
	for frame in 0..4000u32 {
		// Keep it busy: refill a cell each frame (a pump).
		let mut d = [0.0; Q];
		d[GAS_OXYGEN] = 50.0;
		let _ =
			r.w.submit_cell(r.key, idx(SIZE / 2, SIZE / 2), GasCmd::Delta(d.into()));
		r.run(1);
		if frame % 500 == 0 {
			eprintln!("soak frame {frame}");
		}
	}
}
