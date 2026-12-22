//! The idle stride of the turf gas field stays inside its tolerance.
//!
//! Tolerance (`TurfGas::STRIDE_TOLERANCE`): while every awake chunk changes by less than 5e-4 of its moles and energy per advance,
//! the field takes up to 4 steps as one advance of that many steps' time. Against the exact scheme after the same number of steps
//! this test requires every cell's moles within 0.1% (and 0.05 K), the conserved moles and energy equal to 1e-6 relative in both
//! runs, and no cell below zero moles.

use vg_core::cow::{ChunkLayout, CowStore};
use vg_core::field::{FieldConfig, FieldState, Geom};
use vg_core::grid::GridDims;
use vg_gas::cell::{GasCell, TurfGas, N};
use vg_gas::gas::ids::GAS_OXYGEN;

const LEN: u32 = 30;
const CAPACITY: f32 = 2500.0;

struct Room {
	cells: CowStore<GasCell>,
	geom: CowStore<Geom>,
	field: FieldState<TurfGas>,
}

/// A row of open turfs with a mild oxygen gradient (a slow exchange, as at idle).
fn room(cap: u32) -> Room {
	let dims = GridDims::new(LEN, 1, 1).unwrap();
	let layout = ChunkLayout::spatial(dims);
	let mut cells = CowStore::new(layout);
	let mut geom = CowStore::new(layout);
	for i in 0..LEN {
		let mut c = GasCell::new([0.0; N], 293.0);
		c.moles[GAS_OXYGEN] = 100.0 + 2.0 * i as f32;
		c.refresh_in(CAPACITY);
		geom.set(i, Geom::cell(CAPACITY));
		cells.set(i, c);
	}
	let mut field = FieldState::new(
		dims,
		FieldConfig {
			dt: 1.0,
			max_substeps: 16,
		},
	);
	field.set_stride_cap(cap);
	Room { cells, geom, field }
}

impl Room {
	fn step(&mut self) {
		self.field.step(&mut self.cells, &self.geom, None);
	}

	fn moles(&self, i: u32) -> f32 {
		self.cells.get(i).unwrap().moles[GAS_OXYGEN]
	}

	fn totals(&self) -> Vec<f64> {
		FieldState::<TurfGas>::totals(&self.cells, &self.geom)
	}
}

#[test]
fn the_stride_stays_within_the_tolerance_of_the_exact_scheme_and_conserves() {
	let (mut exact, mut strided) = (room(1), room(4));
	let start = exact.totals();
	for step in 0..400 {
		exact.step();
		strided.step();
		for run in [&exact, &strided] {
			for (a, b) in run.totals().iter().zip(&start) {
				assert!(
					(a - b).abs() <= 1e-6 * b.abs().max(1.0),
					"conservation at step {step}: {a} vs {b}"
				);
			}
		}
		for i in 0..LEN {
			assert!(
				strided.moles(i) >= 0.0,
				"negative moles in cell {i} at step {step}"
			);
		}
	}
	let worst = (0..LEN)
		.map(|i| (exact.moles(i) - strided.moles(i)).abs() / exact.moles(i).max(1.0))
		.fold(0.0f32, f32::max);
	assert!(
		worst <= 1e-3,
		"the strided run drifted {worst} (relative) from the exact one"
	);
	let worst_t = (0..LEN)
		.map(|i| {
			(exact.cells.get(i).unwrap().temperature - strided.cells.get(i).unwrap().temperature)
				.abs()
		})
		.fold(0.0f32, f32::max);
	assert!(
		worst_t <= 0.05,
		"the strided run's temperature drifted {worst_t} K"
	);
	let stats = strided.field.stats();
	eprintln!(
		"gas stride: advances {} skipped {} stride {} changes {}",
		stats.steps, stats.skipped_steps, stats.stride, stats.stride_changes
	);
	assert!(
		stats.skipped_steps > 0,
		"the idle stride never skipped a step: {stats:?}"
	);
}

/// The implicit bulk solve gives bit-identical cells for any thread count: a room at three pressures beside a space edge, stepped in
/// pools of 1, 3 and 8 threads (the Gauss-Seidel sweeps run in one fixed order, whatever the pool).
#[test]
fn the_implicit_bulk_solve_is_bit_identical_across_thread_counts() {
	let run = |threads: usize| {
		let pool = rayon::ThreadPoolBuilder::new()
			.num_threads(threads)
			.build()
			.unwrap();
		pool.install(|| {
			let mut r = room(1);
			for i in 0..LEN {
				let mut c = GasCell::new([0.0; N], 293.0);
				c.moles[GAS_OXYGEN] = [300.0, 100.0, 30.0][(i * 3 / LEN) as usize];
				c.refresh_in(CAPACITY);
				r.cells.set(i, c);
			}
			r.geom.set(
				0,
				Geom {
					capacity: CAPACITY,
					blocked: vg_core::grid::Dir::NONE,
					reservoir: true,
				},
			);
			r.cells.set(0, GasCell::new([0.0; N], 2.7));
			for _ in 0..40 {
				r.step();
			}
			(0..LEN)
				.map(|i| r.cells.get(i).unwrap().moles[GAS_OXYGEN].to_bits())
				.collect::<Vec<_>>()
		})
	};
	let one = run(1);
	assert_eq!(run(3), one);
	assert_eq!(run(8), one);
}

/// The same room embedded in a wider grid exercises the sparse solver index.
/// It straddles both spatial chunk seams and includes reservoirs at both ends.
fn pressure_room(width: u32, side: u32) -> Room {
	pressure_regions(width, side, 1)
}

/// Separate the rooms by a single row with no live edges.
fn pressure_regions(width: u32, side: u32, rooms: u32) -> Room {
	let dims = GridDims::new(width, (side + 1) * rooms - 1, 1).unwrap();
	let layout = ChunkLayout::spatial(dims);
	let mut cells = CowStore::new(layout);
	let mut geom = CowStore::new(layout);
	for y in 0..(side + 1) * rooms - 1 {
		if y % (side + 1) == side {
			continue;
		}
		for x in 0..side {
			let i = y * width + x;
			if (x == 0 || x == side - 1) && y % (side + 1) == side / 2 {
				geom.set(i, Geom::reservoir(CAPACITY));
				continue;
			}
			let mut c = GasCell::new([0.0; N], 293.0);
			c.moles[GAS_OXYGEN] =
				[300.0, 100.0, 30.0][(x * 3 / side) as usize] + (y / (side + 1)) as f32;
			c.refresh_in(CAPACITY);
			geom.set(i, Geom::cell(CAPACITY));
			cells.set(i, c);
		}
	}
	let mut field = FieldState::new(
		dims,
		FieldConfig {
			dt: 1.0,
			max_substeps: 16,
		},
	);
	field.set_stride_cap(1);
	Room { cells, geom, field }
}

#[test]
fn pressure_dense_and_sparse_indices_match_bit_for_bit() {
	const SIDE: u32 = 35;
	const WIDE: u32 = 512;
	let mut dense = pressure_room(SIDE, SIDE);
	let mut sparse = pressure_room(WIDE, SIDE);
	for _ in 0..6 {
		dense.step();
		sparse.step();
		assert_eq!(
			dense.field.stats().implicit_sweeps,
			sparse.field.stats().implicit_sweeps
		);
		for y in 0..SIDE {
			for x in 0..SIDE {
				let a = dense.cells.get(y * SIDE + x).unwrap();
				let b = sparse.cells.get(y * WIDE + x).unwrap();
				assert!(a
					.moles
					.pairs(&b.moles)
					.all(|(_, x, y)| x.to_bits() == y.to_bits()));
				assert_eq!(a.temperature.to_bits(), b.temperature.to_bits());
			}
		}
		assert!(dense
			.field
			.ledger()
			.iter()
			.zip(sparse.field.ledger())
			.all(|(a, b)| a.to_bits() == b.to_bits()));
	}
}

#[test]
#[ignore = "release pressure solver benchmark, excludes room setup"]
fn open_pressure_benchmark() {
	let pool = rayon::ThreadPoolBuilder::new()
		.num_threads(4)
		.build()
		.unwrap();
	pool.install(|| {
		for size in [64, 128, 256] {
			let mut r = pressure_room(size, size);
			let start = std::time::Instant::now();
			for _ in 0..8 {
				r.step();
			}
			let elapsed = start.elapsed();
			let (stats, times) = r.field.stats_and_times();
			eprintln!("pressure {size}x{size}: {elapsed:?}/8 steps, setup {} us, flux {} us, final edges {}, sweeps {}, center {}", times.setup, times.flux, stats.edges, stats.implicit_sweeps, r.moles(size * size / 2 + size / 2));
		}
	});
}

#[test]
fn only_changed_geometry_reclassifies_a_reservoir_chunk() {
	let mut r = room(1);
	for i in 16..LEN {
		r.geom.set(i, Geom::reservoir(CAPACITY));
	}
	r.step();
	assert_eq!(r.field.stats().touched_chunks, 1);
	let fixed = r.moles(16);
	r.step();
	assert_eq!(r.field.stats().woke_geom, 0);
	assert_eq!(r.moles(16), fixed);
	r.geom.set(16, Geom::cell(CAPACITY));
	r.cells.set(16, GasCell::new([0.0; N], 293.0));
	r.step();
	assert_eq!(r.field.stats().woke_geom, 1);
	assert_eq!(r.field.stats().touched_chunks, 2);
	assert!(r.moles(16) > 0.0);
	r.geom.set(16, Geom::reservoir(CAPACITY));
	let fixed = r.moles(16);
	r.step();
	assert_eq!(r.field.stats().touched_chunks, 1);
	assert_eq!(r.moles(16), fixed);
}

#[test]
fn separate_and_joined_pressure_regions_match_across_worker_counts() {
	const SIDE: u32 = 48;
	let run = |threads| {
		let pool = rayon::ThreadPoolBuilder::new()
			.num_threads(threads)
			.build()
			.unwrap();
		pool.install(|| {
			let mut r = pressure_regions(SIDE, SIDE, 4);
			let mut trace = Vec::new();
			for step in 0..3 {
				let bridge = SIDE * SIDE + 1;
				if step == 1 {
					r.geom.set(bridge, Geom::cell(CAPACITY));
				} else if step == 2 {
					r.geom.set(bridge, Geom::reservoir(CAPACITY));
				}
				r.step();
				assert!(r.field.stats().implicit_sweeps > 1);
				let mut bits = Vec::new();
				for y in 0..(SIDE + 1) * 4 - 1 {
					for x in 0..SIDE {
						let c = r.cells.get(y * SIDE + x).unwrap();
						bits.extend(
							c.moles
								.entries()
								.flat_map(|(id, value)| [id as u32, value.to_bits()]),
						);
						bits.push(c.temperature.to_bits());
					}
				}
				let ledger: Vec<_> = r.field.ledger().iter().copied().map(f64::to_bits).collect();
				trace.push((bits, ledger, r.field.stats()));
			}
			trace
		})
	};
	let one = run(1);
	for threads in [2, 4] {
		let result = run(threads);
		for (a, b) in one.iter().zip(result) {
			assert!(a.0 == b.0, "cell bits changed at {threads} threads");
			assert_eq!(a.1, b.1);
			assert_eq!(a.2, b.2);
		}
	}
}
