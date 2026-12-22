//! A read-only view of Verdigris state for the RustyDream runtime's parallel worker phases.
//!
//! Verdigris keeps its state in thread-locals of the thread that calls it (the world thread): the mixture slab (`MIXES`),
//! the turf generations, the world (`WORLD`: turf gas cells, heat bodies) and the heat coupling table. A worker thread
//! cannot reach a thread-local of another thread, so every Verdigris read made by a worker went back to the world thread
//! (an "assist"), about eight times per station run.
//!
//! [`SectionView::open`] takes plain pointers to those thread-locals' contents, without a borrow, on the world thread. The
//! runtime opens a view when a worker phase starts and drops it after every worker thread of the phase has joined. While a
//! view is open, workers (and the world thread working as one) serve the eight pure reads the runtime lists from it
//! ([`SectionView::read`]).
//!
//! **Why this is a shared immutable borrow, not a copy.** Copying the slab and the turf gas field for every phase would
//! cost megabytes per phase. Instead, the view relies on these facts:
//!
//! * Nothing writes this state while a view is open. Gas and heat change only inside `vg_frame` (kernel phase N) or
//!   inside a bind called from DM. During a worker phase the world thread runs no kernel phase and no DM outside the
//!   workers, and the workers call no other native (the runtime's gate stops a run before any native that is not on its
//!   read list).
//! * That is enforced, not assumed. Every path that borrows the state mutably calls [`tripwire`] first:
//!   * `with_world`: a debug build panics; a release build refuses with an error.
//!   * `with_mixes`, the direct borrows of `WORLD`, the turf generations and the coupling table: these return no
//!     `Result`, so they panic in every build.
//! * The read paths take `&self` only and touch no interior mutability. `MainPort::read` reads the overlay map and the
//!   pinned view (`CowStore::get`). `World::read` clones the component row. A mixture slot's revision is a plain `u32`.
//!   Frames run on Verdigris's own pool against the frame's own world box, never the ports read here.
//! * The pointers are valid for the view's life. The thread-locals belong to the world thread, which outlives the view;
//!   the view is dropped on that thread, after the workers have joined.
//!
//! A read the view cannot answer exactly as the bind would (a pipe mixture, a stale or invalid handle, an argument of the
//! wrong kind) returns `None`, and the runtime serves it on the world thread the ordinary way, which reports what is
//! wrong.

use std::cell::Cell;
use std::collections::HashMap;

use vg_core::entity::EntityId;
use vg_core::field::FieldKey;
use vg_core::world::World;
use vg_gas::cell::TurfGas;

use crate::gas::mix::Mixes;

/// Reproducible runs (the runtime's state digest): frames and jobs finish before the call that started them returns
/// (`vg_core::sim::set_synchronous_frames`, `vg_core::jobs::set_synchronous`), so DM sees the same Verdigris state at the
/// same points on every run. Off by default.
pub fn set_reproducible(on: bool) {
    vg_core::sim::set_synchronous_frames(on);
    vg_core::jobs::set_synchronous(on);
}

thread_local! {
    /// Views open on this thread (the world thread).
    static OPEN: Cell<u32> = const { Cell::new(0) };
}

/// Whether a section view is open on this thread. Every mutable borrow of the state a view reads calls this first: a debug
/// build panics here (naming the caller), a release build returns `true` for the caller to refuse.
#[track_caller]
pub(crate) fn tripwire() -> bool {
    let open = OPEN.with(Cell::get) > 0;
    debug_assert!(!open, "verdigris state written while a section view is open, at {}", std::panic::Location::caller());
    open
}

/// [`tripwire`] for an accessor that returns no `Result`: the write is refused by a panic in every build.
#[track_caller]
pub(crate) fn refuse_write<T: ?Sized>(x: &T) -> &T {
    assert!(!tripwire(), "verdigris state written while a section view is open, at {}", std::panic::Location::caller());
    x
}

/// The answer of a read served from a view, as the bind returns it.
#[derive(Clone, Debug, PartialEq)]
pub enum ViewAnswer {
    /// A number.
    Num(f32),
    /// A list of numbers.
    Nums(Vec<f32>),
    /// `null`.
    Null,
}

/// The reads a view serves. Each answers exactly as its bind (`gas/binds.rs`, `heat.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewRead {
    /// `read_gas_sample`: pressure, temperature, volume, total moles, heat capacity, then (id, moles) pairs.
    GasSample,
    /// `return_pressure_hook`.
    Pressure,
    /// `return_temperature_hook`.
    Temperature,
    /// `total_moles_hook`.
    TotalMoles,
    /// `return_volume_hook`.
    Volume,
    /// `get_moles_hook` (the argument is the gas id).
    Moles,
    /// `hook_mix_revision`.
    Revision,
    /// `heat_body_state` (the handle is the body handle, not a mixture).
    HeatBodyState,
}

impl ViewRead {
    /// The read a bind's export name (`<fn>_ffi`) is, if the view serves it.
    #[must_use]
    pub fn of_symbol(symbol: &str) -> Option<Self> {
        Some(match symbol {
            "read_gas_sample_ffi" => Self::GasSample,
            "return_pressure_hook_ffi" => Self::Pressure,
            "return_temperature_hook_ffi" => Self::Temperature,
            "total_moles_hook_ffi" => Self::TotalMoles,
            "return_volume_hook_ffi" => Self::Volume,
            "get_moles_hook_ffi" => Self::Moles,
            "hook_mix_revision_ffi" => Self::Revision,
            "heat_body_state_ffi" => Self::HeatBodyState,
            _ => return None,
        })
    }
}

/// A read-only view of the state the listed reads use (module docs: why it is sound).
pub struct SectionView {
    mixes: *const Mixes,
    gens: *const HashMap<u32, u32>,
    /// `None` when the world is not built (only main mixtures are read then).
    world: Option<*const World>,
    couplings: *const HashMap<(u32, u8), (u8, EntityId)>,
    turf: Option<FieldKey<TurfGas>>,
}

// SAFETY: a view hands out only shared references to state nothing mutates while it is open (every mutable borrow on the
// owning thread trips `tripwire`, and no other thread can reach those thread-locals), and every read path is `&self` with no
// interior mutability (module docs). Shared reads of immutable data from several threads are data-race free.
unsafe impl Sync for SectionView {}

impl SectionView {
    /// Opens a view on the calling thread (the thread that calls Verdigris). `None` when Verdigris is shut down, or when any
    /// of the state is borrowed right now (then nothing may read it concurrently). Before the world is built only main
    /// mixtures are read from it.
    #[must_use]
    pub fn open() -> Option<Self> {
        let (mixes, gens) = crate::gas::mix::view_parts()?;
        let world = match crate::world::view_world() {
            crate::world::ViewWorld::Built(w) => Some(w),
            crate::world::ViewWorld::Unbuilt => None,
            crate::world::ViewWorld::Unavailable => return None,
        };
        let couplings = crate::heat::view_couplings()?;
        let turf = crate::gas::turf_key().ok();
        OPEN.with(|o| o.set(o.get() + 1));
        Some(Self { mixes, gens, world, couplings, turf })
    }

    /// Serves `read` for `id` (a mixture handle with the generation `held` it was stamped with, or a heat body handle for
    /// [`ViewRead::HeatBodyState`]) and `arg` (the gas id of [`ViewRead::Moles`]). `None`: the view cannot answer as the bind
    /// would; serve it the ordinary way.
    #[must_use]
    pub fn read(&self, read: ViewRead, id: f32, held: Option<f32>, arg: Option<f32>) -> Option<ViewAnswer> {
        // SAFETY: the pointers came from the owning thread's thread-locals at `open`, which outlive the view, and the state
        // they point to is not mutated while the view is open (`tripwire`; module docs). Only shared references are made.
        let (mixes, gens, world, couplings) = unsafe { (&*self.mixes, &*self.gens, self.world.map(|w| &*w), &*self.couplings) };
        if read == ViewRead::HeatBodyState {
            return crate::heat::view_body_state(world?, couplings, id)
                .map(|row| row.map_or(ViewAnswer::Null, |r| ViewAnswer::Nums(r.to_vec())));
        }
        let (mix, revision) = crate::gas::mix::view_mixture(mixes, gens, world, self.turf, id, held)?;
        Some(match read {
            ViewRead::GasSample => {
                let mut values = vec![mix.return_pressure(), mix.get_temperature(), mix.volume, mix.total_moles(), mix.heat_capacity()];
                for (gas, amount) in mix.iter_moles() {
                    #[allow(clippy::cast_precision_loss)]
                    values.extend([gas as f32, amount]);
                }
                ViewAnswer::Nums(values)
            }
            ViewRead::Pressure => ViewAnswer::Num(mix.return_pressure()),
            ViewRead::Temperature => ViewAnswer::Num(mix.get_temperature()),
            ViewRead::TotalMoles => ViewAnswer::Num(mix.total_moles()),
            ViewRead::Volume => ViewAnswer::Num(mix.volume),
            ViewRead::Moles => ViewAnswer::Num(mix.get_moles(vg_gas::gas::gas_idx_from_value(arg?).ok()?)),
            #[allow(clippy::cast_precision_loss)]
            ViewRead::Revision => ViewAnswer::Num((revision & 0x00FF_FFFF) as f32),
            ViewRead::HeatBodyState => unreachable!("answered above"),
        })
    }
}

impl Drop for SectionView {
    fn drop(&mut self) {
        OPEN.with(|o| o.set(o.get() - 1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gas::mix::{self, MixRef};
    use vg_gas::gas::Mixture;

    /// A view answers the bind's reads, and every write path trips while it is open (a debug build panics in
    /// [`tripwire`]; a release build refuses `with_world` and panics in the accessors that return no `Result`).
    #[test]
    fn a_view_reads_and_refuses_writes_while_open() {
        let mut m = Mixture::from_vol(1234.0);
        m.set_temperature(321.0);
        let slot = mix::alloc(m).expect("alloc");
        let r = MixRef::Main(slot);
        #[allow(clippy::cast_precision_loss)]
        let (id, held) = (r.id() as f32, mix::generation(r) as f32);
        let view = SectionView::open().expect("a view opens");
        assert_eq!(view.read(ViewRead::Volume, id, Some(held), None), Some(ViewAnswer::Num(1234.0)));
        assert_eq!(view.read(ViewRead::Temperature, id, Some(held), None), Some(ViewAnswer::Num(321.0)));
        // A stale generation or a missing one is not answered (the bind would report it).
        assert_eq!(view.read(ViewRead::Volume, id, Some(held + 1.0), None), None);
        assert_eq!(view.read(ViewRead::Volume, id, None, None), None);
        // Writes trip.
        let world = std::panic::catch_unwind(|| crate::world::with_world(|_| Ok(())));
        assert!(!matches!(world, Ok(Ok(()))), "with_world ran under an open view");
        let slab = std::panic::catch_unwind(|| mix::alloc(Mixture::from_vol(1.0)));
        assert!(slab.is_err(), "the mixture slab was written under an open view");
        let gens = std::panic::catch_unwind(|| mix::bump_turf_generation(7));
        assert!(gens.is_err(), "a turf generation was bumped under an open view");
        // Nothing changed, and once the view is dropped writes run again.
        assert_eq!(view.read(ViewRead::Volume, id, Some(held), None), Some(ViewAnswer::Num(1234.0)));
        drop(view);
        assert!(!tripwire());
        assert!(mix::alloc(Mixture::from_vol(1.0)).is_ok());
    }

    /// A view's reads from other threads equal the owning thread's.
    #[test]
    fn a_view_is_read_from_other_threads() {
        let mut m = Mixture::from_vol(700.0);
        m.set_temperature(250.0);
        let slot = mix::alloc(m).expect("alloc");
        let r = MixRef::Main(slot);
        #[allow(clippy::cast_precision_loss)]
        let (id, held) = (r.id() as f32, mix::generation(r) as f32);
        let view = SectionView::open().expect("a view opens");
        let here = view.read(ViewRead::GasSample, id, Some(held), None);
        assert!(here.is_some());
        std::thread::scope(|s| {
            let hs: Vec<_> = (0..4).map(|_| s.spawn(|| (0..1000).map(|_| view.read(ViewRead::GasSample, id, Some(held), None)).collect::<Vec<_>>())).collect();
            for h in hs {
                assert!(h.join().unwrap().iter().all(|a| *a == here));
            }
        });
    }
}
