//! One shard of the generated native bodies (`runtime/docs/aot.md` "Building"): the `game-aot-s<k>` crates all build this file,
//! each over its own `game-aot/src/gen/s<k>.rs` (written by `aot-gen`, build output, not committed; absent: the shard is empty).
//! A body sits in the shard its label's hash picks (`aot-gen` `shard_of`), so a changed proc rebuilds one shard, and [`world_entries`] instantiates the bodies for the
//! server's host here: the code generation for them runs in this crate, after `bworld`, not inside it.

use rustydream_bvm::aot::AotHost;
use rustydream_bvm::aot::Entry;

#[cfg(aot_gen)]
#[allow(unused_mut, unused_variables, unused_assignments, unused_labels, unreachable_code, clippy::all)]
mod generated {
    include!(env!("AOT_SHARD_FILE"));
}

/// Whether this shard was built with a generated file.
pub const GENERATED: bool = cfg!(aot_gen);

/// This shard's bodies, for host type `H` (the corpus test runs them on its own host).
pub fn entries<H: AotHost>() -> Vec<Entry<H>> {
    let mut v = Vec::new();
    #[cfg(aot_gen)]
    generated::push(&mut v);
    v
}

/// This shard's bodies for the server's world.
pub fn world_entries() -> Vec<Entry<rustydream_bworld::World>> {
    entries::<rustydream_bworld::World>()
}
