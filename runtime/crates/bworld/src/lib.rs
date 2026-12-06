//! The world side of the BYOND path: built from a `ProgramImage`.
//!
//! * `names`: the string table plus run-time strings.
//! * `types` (stage 1): the type tree, effective variable tables, proc lookup.
//! * `world` (stages 2, 3): globals, objects, instance overrides.
//! * `map` (stage 3): the compiled map.
//! * `boot`: the `boot-image` command's stages and their log.

pub mod boot;
pub mod map;
pub mod names;
pub mod types;
pub mod value;
pub mod world;

pub use value::{ListId, ObjId, Value};
pub use world::{Gap, World};
