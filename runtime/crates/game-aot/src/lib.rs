//! Generated native bodies of DM procs (`runtime/docs/aot.md`). `aot-gen` writes them into `src/gen/` (build output, ignored by
//! git): one function per proc shape, generic over the host, each a state machine over the proc's resume points that runs the
//! interpreter's own per-instruction methods (`Vm::op_*`). [`entries`] lists them for `Vm::install_aot`; with no `src/gen` the
//! list is empty and the server interprets every proc.

use rustydream_bvm::Host;
use rustydream_bvm::aot::Entry;

#[cfg(aot_gen)]
#[allow(unused_mut, unused_variables, unused_assignments, unused_labels, unreachable_code, clippy::all)]
#[path = "gen/mod.rs"]
mod generated;

/// Every generated body, for host type `H`.
pub fn entries<H: Host>() -> Vec<Entry<H>> {
    #[cfg(aot_gen)]
    {
        generated::entries::<H>()
    }
    #[cfg(not(aot_gen))]
    {
        Vec::new()
    }
}

/// Whether this build carries generated code (`src/gen` was present).
pub const GENERATED: bool = cfg!(aot_gen);
