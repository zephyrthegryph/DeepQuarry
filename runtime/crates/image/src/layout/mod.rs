//! The object layout a program's types give (aot-5, `runtime/docs/aot.md` "Fixed field positions"): each type's variables,
//! defaults, storage slots (prefix-compatible: a child keeps its parent's slots) and procs, built from the image alone, so the
//! host that stores objects and the generator that writes native bodies use one layout.

pub mod names;
pub mod types;
