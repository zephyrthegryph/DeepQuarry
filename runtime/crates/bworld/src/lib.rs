//! The world side of the BYOND path: built from a `ProgramImage`.
//!
//! * `names`: ids of the builtin variable names.
//! * `types` (stage 1): the type tree, effective variable tables, proc lookup.
//! * `world` (stages 2, 3): the object store, globals' init order, instance overrides.
//! * `host` (stage 4): `impl Host for World`, what the interpreter calls.
//! * `database`: the built-in `/database` and `/database/query` (sqlite).
//! * `files`: file(), savefiles, icons and filters (host values that are not objects of an image type).
//! * `map` (stage 3): the compiled map.
//! * `run` (stage 5): the boot sequence and its scheduler.
//! * `boot`: the `boot-image` command and its stage log.
//! * `census`: runtime errors grouped by failing opcode and message shape (the boot report's census tables).
//! * `net`: the network side: `world.OpenPort`, the queue of client events the scheduler drains each tick.
//! * `mapnet`: the world side of the map stream: marked changes, per-publish snapshots, one frame per client.
//! * `sight`: the visibility kernel behind view(), oview(), viewers(), hearers() and the order of range().

pub mod aot;
pub mod boot;
pub mod census;
pub mod client;
pub mod conformance;
pub mod database;
pub mod digest;
pub mod ext;
pub mod files;
pub mod host;
pub mod icons;
pub mod infercheck;
pub mod map;
pub mod mapnet;
pub mod matrix;
pub mod net;
pub mod pcsample;
pub mod run;
pub mod savefile_byond;
pub mod sight;
pub mod stackdump;
pub mod world;

/// The type table and builtin names live with the image (`rustydream_image::layout`): the generator builds the same layout.
pub use rustydream_image::layout::{names, types};
pub use rustydream_bvm::{ListId, ObjId, Value};
pub use world::World;
