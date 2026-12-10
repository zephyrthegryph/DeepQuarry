//! Generated native bodies of DM procs (`runtime/docs/aot.md`). `aot-gen` writes them into `src/gen/s<k>.rs` (build output,
//! ignored by git), one file per shard crate `game-aot-s0` .. `-s7`: one function per proc shape, generic over the host, each a
//! state machine over the proc's resume points that runs the interpreter's own per-instruction methods (`Vm::op_*`). This crate
//! lists every shard's bodies: [`world_entries`] for the server (each shard instantiates its bodies for the world itself, so
//! their code generation runs in the shards, in parallel and only for the shards that changed), [`entries`] for another host
//! (the corpus test). With no `src/gen` the lists are empty and the server interprets every proc.

use rustydream_bvm::aot::AotHost;
use rustydream_bvm::aot::Entry;

/// Every generated body, for host type `H`.
pub fn entries<H: AotHost>() -> Vec<Entry<H>> {
    let mut v = rustydream_game_aot_s0::entries::<H>();
    v.extend(rustydream_game_aot_s1::entries::<H>());
    v.extend(rustydream_game_aot_s2::entries::<H>());
    v.extend(rustydream_game_aot_s3::entries::<H>());
    v.extend(rustydream_game_aot_s4::entries::<H>());
    v.extend(rustydream_game_aot_s5::entries::<H>());
    v.extend(rustydream_game_aot_s6::entries::<H>());
    v.extend(rustydream_game_aot_s7::entries::<H>());
    v
}

/// Every generated body for the server's world (what `bworld::aot::register` takes).
pub fn world_entries() -> Vec<Entry<rustydream_bworld::World>> {
    let mut v = rustydream_game_aot_s0::world_entries();
    v.extend(rustydream_game_aot_s1::world_entries());
    v.extend(rustydream_game_aot_s2::world_entries());
    v.extend(rustydream_game_aot_s3::world_entries());
    v.extend(rustydream_game_aot_s4::world_entries());
    v.extend(rustydream_game_aot_s5::world_entries());
    v.extend(rustydream_game_aot_s6::world_entries());
    v.extend(rustydream_game_aot_s7::world_entries());
    v
}

/// Whether this build carries generated code (any shard found its `src/gen` file).
pub const GENERATED: bool = rustydream_game_aot_s0::GENERATED
    || rustydream_game_aot_s1::GENERATED
    || rustydream_game_aot_s2::GENERATED
    || rustydream_game_aot_s3::GENERATED
    || rustydream_game_aot_s4::GENERATED
    || rustydream_game_aot_s5::GENERATED
    || rustydream_game_aot_s6::GENERATED
    || rustydream_game_aot_s7::GENERATED;
