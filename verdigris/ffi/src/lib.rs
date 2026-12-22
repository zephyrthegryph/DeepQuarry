//! `vg-ffi`: BYOND binds. byondapi-sys is 32-bit only, so this crate builds for
//! the i686 targets only; everything it calls lives in host-buildable crates.
//!
//! Every bind is declared with `#[auxmacros::bind]`, which turns a panic into a
//! DM runtime instead of unwinding across the FFI boundary. The DM side is
//! generated: see `tools/build/lib/verdigris_bindings.ts`.

// Each module keeps its thread-local storage private. Serialize borrowed
// values in field order and install only after decoding the complete block.
#[cfg(feature = "inproc")]
macro_rules! checkpoint_locals {
    ($($name:ident: $ty:ty),+ $(,)?) => {
        pub(crate) struct SaveLocals;
        impl serde::Serialize for SaveLocals {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
                use serde::ser::SerializeTuple;
                let mut out = serializer.serialize_tuple([$(stringify!($name)),+].len())?;
                $($name.with(|slot| out.serialize_element(slot))?;)+
                out.end()
            }
        }

        #[derive(serde::Deserialize)]
        #[allow(non_snake_case)]
        pub(crate) struct SavedLocals { $($name: $ty,)+ }
        impl SavedLocals {
            pub(crate) fn install(self) {
                $($name.set(self.$name);)+
            }
        }
    };
}

mod abi;
mod adjacency;
pub use adjacency::{AdjacencyRow, adjacency_checkpoint, restore_adjacency};
pub mod allocator;
pub mod arg;
mod bulk;
mod chem;
mod corners;
pub use corners::{CornerCheckpoint, LegacyCornerCheckpoint, legacy_checkpoint, lighting_checkpoint, restore_lighting};
pub mod entity;
pub mod frame;
mod gas;
pub use auxcallback::held;
mod heat;
mod heat_net;
#[cfg(feature = "inproc")]
pub use gas::mix::{MixtureCheckpoint, MixtureEdit, capture_mixture_edits, mixture_checkpoint, restore_mixture_edit, restore_mixtures};
#[cfg(feature = "inproc")]
pub use heat_net::{HeatCheckpoint, HeatEdit, heat_checkpoint, heat_edit, restore_heat, restore_heat_edit, heat_edge_set_applies};
mod heat_regulator;
mod jobs;
mod layout;
mod lifecycle;
mod log_writer;
mod metrics;
mod pipes;
mod power;
pub mod propagate;
pub mod registry;
mod sched;
/// A read-only view of the state the runtime's worker phases read (`section_view.rs`).
pub mod section_view;
pub mod sense;
mod sight;
pub mod world;

#[cfg(test)]
mod boot_memory_tests;
#[cfg(all(test, feature = "inproc"))]
mod dock_tests;

// The boot-memory tests read the Rust heap peak, so the unit-test binary counts
// allocations the way the DLL does (verdigris/src/lib.rs).
#[cfg(test)]
#[global_allocator]
static TEST_ALLOCATOR: allocator::TrackingAllocator = allocator::TrackingAllocator;
