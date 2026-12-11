//! Whole-program value-kind inference over a `ProgramImage`: which kinds of value each storage location (field, global,
//! local, argument, return) can ever hold. `runtime/docs/type_inference.md`.

#[cfg(feature = "check")]
pub mod check;
pub mod declared;
pub mod guard;
pub mod hier;
pub mod interp;
pub mod lattice;
pub mod model;
pub mod report;
pub mod table;
pub mod typed;
