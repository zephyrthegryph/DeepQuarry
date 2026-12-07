//! A reference interpreter for BYOND's compiled instructions.
//!
//! [`ops`] is the semantics table (one row per opcode); [`Vm`] executes a
//! `rustydream_image::ProgramImage` against a [`Host`] that owns objects and
//! the world. See `runtime/docs/byond_ops.md`.

pub mod conformance;
pub mod ops;

pub mod aot;
pub mod arith;
mod calls;
mod codec;
mod coverage;
pub mod fxhash;
pub mod fieldic;
mod fastcode;
mod host;
mod ids;
mod lifetime;
mod list;
mod regex;
pub mod replace;
mod regexvm;
mod rng;
mod sched;
mod simple;
pub mod stackprof;
pub mod text;
mod value;
mod vars;
mod vm;

pub use coverage::{route, Route, CORE};
pub use host::{FieldSlot, Host, HostResult, Name};
pub use ids::{ListId, ObjId};
pub use lifetime::LifetimeStats;
pub use list::{Counts, DmList, ListMut, ListStore};
pub use sched::{Scheduler, DEFAULT_SLICE};
pub use value::{format_number, format_sig, Text, Value};
pub use vm::{note_allocation, Counters, Fiber, Outcome, Trap, Vm, VmError, ALLOCATIONS, COUNT_ALLOCATIONS, CURRENT_OP, DUMP_REQUEST};
