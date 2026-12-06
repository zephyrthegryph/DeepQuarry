//! The world side of the BYOND path: built from a `ProgramImage`.
//!
//! * `names`: ids of the builtin variable names.
//! * `types` (stage 1): the type tree, effective variable tables, proc lookup.
//! * `world` (stages 2, 3): the object store, globals' init order, instance overrides.
//! * `host` (stage 4): `impl Host for World`, what the interpreter calls.
//! * `files`: file(), savefiles, icons and filters (host values that are not objects of an image type).
//! * `map` (stage 3): the compiled map.
//! * `run` (stage 5): the boot sequence and its scheduler.
//! * `boot`: the `boot-image` command and its stage log.

pub mod boot;
pub mod ext;
pub mod files;
pub mod host;
pub mod map;
pub mod names;
pub mod run;
pub mod types;
pub mod world;

pub use rustydream_bvm::{ListId, ObjId, Value};
pub use world::World;
