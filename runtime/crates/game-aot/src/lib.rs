//! Generated native bodies of DM procs (`runtime/docs/aot.md`). `aot-gen` writes them into `src/gen/s<k>.rs` (build output,
//! ignored by git), one file per shard crate `game-aot-s0` .. `-s63`: one function per proc shape, generic over the host, each a
//! state machine over the proc's resume points that runs the interpreter's own per-instruction methods (`Vm::op_*`). This crate
//! lists every shard's bodies: [`world_entries`] for the server (each shard instantiates its bodies for the world itself, so
//! their code generation runs in the shards, in parallel and only for the shards that changed), [`entries`] for another host
//! (the corpus test). With no `src/gen` the lists are empty and the server interprets every proc.

use rustydream_bvm::aot::AotHost;
use rustydream_bvm::aot::Entry;

/// Every generated body, for host type `H`.
pub fn entries<H: AotHost>() -> Vec<Entry<H>> {
    let mut v = Vec::new();
    v.extend(rustydream_game_aot_s0::entries::<H>());
    v.extend(rustydream_game_aot_s1::entries::<H>());
    v.extend(rustydream_game_aot_s2::entries::<H>());
    v.extend(rustydream_game_aot_s3::entries::<H>());
    v.extend(rustydream_game_aot_s4::entries::<H>());
    v.extend(rustydream_game_aot_s5::entries::<H>());
    v.extend(rustydream_game_aot_s6::entries::<H>());
    v.extend(rustydream_game_aot_s7::entries::<H>());
    v.extend(rustydream_game_aot_s8::entries::<H>());
    v.extend(rustydream_game_aot_s9::entries::<H>());
    v.extend(rustydream_game_aot_s10::entries::<H>());
    v.extend(rustydream_game_aot_s11::entries::<H>());
    v.extend(rustydream_game_aot_s12::entries::<H>());
    v.extend(rustydream_game_aot_s13::entries::<H>());
    v.extend(rustydream_game_aot_s14::entries::<H>());
    v.extend(rustydream_game_aot_s15::entries::<H>());
    v.extend(rustydream_game_aot_s16::entries::<H>());
    v.extend(rustydream_game_aot_s17::entries::<H>());
    v.extend(rustydream_game_aot_s18::entries::<H>());
    v.extend(rustydream_game_aot_s19::entries::<H>());
    v.extend(rustydream_game_aot_s20::entries::<H>());
    v.extend(rustydream_game_aot_s21::entries::<H>());
    v.extend(rustydream_game_aot_s22::entries::<H>());
    v.extend(rustydream_game_aot_s23::entries::<H>());
    v.extend(rustydream_game_aot_s24::entries::<H>());
    v.extend(rustydream_game_aot_s25::entries::<H>());
    v.extend(rustydream_game_aot_s26::entries::<H>());
    v.extend(rustydream_game_aot_s27::entries::<H>());
    v.extend(rustydream_game_aot_s28::entries::<H>());
    v.extend(rustydream_game_aot_s29::entries::<H>());
    v.extend(rustydream_game_aot_s30::entries::<H>());
    v.extend(rustydream_game_aot_s31::entries::<H>());
    v.extend(rustydream_game_aot_s32::entries::<H>());
    v.extend(rustydream_game_aot_s33::entries::<H>());
    v.extend(rustydream_game_aot_s34::entries::<H>());
    v.extend(rustydream_game_aot_s35::entries::<H>());
    v.extend(rustydream_game_aot_s36::entries::<H>());
    v.extend(rustydream_game_aot_s37::entries::<H>());
    v.extend(rustydream_game_aot_s38::entries::<H>());
    v.extend(rustydream_game_aot_s39::entries::<H>());
    v.extend(rustydream_game_aot_s40::entries::<H>());
    v.extend(rustydream_game_aot_s41::entries::<H>());
    v.extend(rustydream_game_aot_s42::entries::<H>());
    v.extend(rustydream_game_aot_s43::entries::<H>());
    v.extend(rustydream_game_aot_s44::entries::<H>());
    v.extend(rustydream_game_aot_s45::entries::<H>());
    v.extend(rustydream_game_aot_s46::entries::<H>());
    v.extend(rustydream_game_aot_s47::entries::<H>());
    v.extend(rustydream_game_aot_s48::entries::<H>());
    v.extend(rustydream_game_aot_s49::entries::<H>());
    v.extend(rustydream_game_aot_s50::entries::<H>());
    v.extend(rustydream_game_aot_s51::entries::<H>());
    v.extend(rustydream_game_aot_s52::entries::<H>());
    v.extend(rustydream_game_aot_s53::entries::<H>());
    v.extend(rustydream_game_aot_s54::entries::<H>());
    v.extend(rustydream_game_aot_s55::entries::<H>());
    v.extend(rustydream_game_aot_s56::entries::<H>());
    v.extend(rustydream_game_aot_s57::entries::<H>());
    v.extend(rustydream_game_aot_s58::entries::<H>());
    v.extend(rustydream_game_aot_s59::entries::<H>());
    v.extend(rustydream_game_aot_s60::entries::<H>());
    v.extend(rustydream_game_aot_s61::entries::<H>());
    v.extend(rustydream_game_aot_s62::entries::<H>());
    v.extend(rustydream_game_aot_s63::entries::<H>());
    v
}

/// Every generated body for the server's world (what `bworld::aot::register` takes).
pub fn world_entries() -> Vec<Entry<rustydream_bworld::World>> {
    let mut v = Vec::new();
    v.extend(rustydream_game_aot_s0::world_entries());
    v.extend(rustydream_game_aot_s1::world_entries());
    v.extend(rustydream_game_aot_s2::world_entries());
    v.extend(rustydream_game_aot_s3::world_entries());
    v.extend(rustydream_game_aot_s4::world_entries());
    v.extend(rustydream_game_aot_s5::world_entries());
    v.extend(rustydream_game_aot_s6::world_entries());
    v.extend(rustydream_game_aot_s7::world_entries());
    v.extend(rustydream_game_aot_s8::world_entries());
    v.extend(rustydream_game_aot_s9::world_entries());
    v.extend(rustydream_game_aot_s10::world_entries());
    v.extend(rustydream_game_aot_s11::world_entries());
    v.extend(rustydream_game_aot_s12::world_entries());
    v.extend(rustydream_game_aot_s13::world_entries());
    v.extend(rustydream_game_aot_s14::world_entries());
    v.extend(rustydream_game_aot_s15::world_entries());
    v.extend(rustydream_game_aot_s16::world_entries());
    v.extend(rustydream_game_aot_s17::world_entries());
    v.extend(rustydream_game_aot_s18::world_entries());
    v.extend(rustydream_game_aot_s19::world_entries());
    v.extend(rustydream_game_aot_s20::world_entries());
    v.extend(rustydream_game_aot_s21::world_entries());
    v.extend(rustydream_game_aot_s22::world_entries());
    v.extend(rustydream_game_aot_s23::world_entries());
    v.extend(rustydream_game_aot_s24::world_entries());
    v.extend(rustydream_game_aot_s25::world_entries());
    v.extend(rustydream_game_aot_s26::world_entries());
    v.extend(rustydream_game_aot_s27::world_entries());
    v.extend(rustydream_game_aot_s28::world_entries());
    v.extend(rustydream_game_aot_s29::world_entries());
    v.extend(rustydream_game_aot_s30::world_entries());
    v.extend(rustydream_game_aot_s31::world_entries());
    v.extend(rustydream_game_aot_s32::world_entries());
    v.extend(rustydream_game_aot_s33::world_entries());
    v.extend(rustydream_game_aot_s34::world_entries());
    v.extend(rustydream_game_aot_s35::world_entries());
    v.extend(rustydream_game_aot_s36::world_entries());
    v.extend(rustydream_game_aot_s37::world_entries());
    v.extend(rustydream_game_aot_s38::world_entries());
    v.extend(rustydream_game_aot_s39::world_entries());
    v.extend(rustydream_game_aot_s40::world_entries());
    v.extend(rustydream_game_aot_s41::world_entries());
    v.extend(rustydream_game_aot_s42::world_entries());
    v.extend(rustydream_game_aot_s43::world_entries());
    v.extend(rustydream_game_aot_s44::world_entries());
    v.extend(rustydream_game_aot_s45::world_entries());
    v.extend(rustydream_game_aot_s46::world_entries());
    v.extend(rustydream_game_aot_s47::world_entries());
    v.extend(rustydream_game_aot_s48::world_entries());
    v.extend(rustydream_game_aot_s49::world_entries());
    v.extend(rustydream_game_aot_s50::world_entries());
    v.extend(rustydream_game_aot_s51::world_entries());
    v.extend(rustydream_game_aot_s52::world_entries());
    v.extend(rustydream_game_aot_s53::world_entries());
    v.extend(rustydream_game_aot_s54::world_entries());
    v.extend(rustydream_game_aot_s55::world_entries());
    v.extend(rustydream_game_aot_s56::world_entries());
    v.extend(rustydream_game_aot_s57::world_entries());
    v.extend(rustydream_game_aot_s58::world_entries());
    v.extend(rustydream_game_aot_s59::world_entries());
    v.extend(rustydream_game_aot_s60::world_entries());
    v.extend(rustydream_game_aot_s61::world_entries());
    v.extend(rustydream_game_aot_s62::world_entries());
    v.extend(rustydream_game_aot_s63::world_entries());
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
    || rustydream_game_aot_s7::GENERATED
    || rustydream_game_aot_s8::GENERATED
    || rustydream_game_aot_s9::GENERATED
    || rustydream_game_aot_s10::GENERATED
    || rustydream_game_aot_s11::GENERATED
    || rustydream_game_aot_s12::GENERATED
    || rustydream_game_aot_s13::GENERATED
    || rustydream_game_aot_s14::GENERATED
    || rustydream_game_aot_s15::GENERATED
    || rustydream_game_aot_s16::GENERATED
    || rustydream_game_aot_s17::GENERATED
    || rustydream_game_aot_s18::GENERATED
    || rustydream_game_aot_s19::GENERATED
    || rustydream_game_aot_s20::GENERATED
    || rustydream_game_aot_s21::GENERATED
    || rustydream_game_aot_s22::GENERATED
    || rustydream_game_aot_s23::GENERATED
    || rustydream_game_aot_s24::GENERATED
    || rustydream_game_aot_s25::GENERATED
    || rustydream_game_aot_s26::GENERATED
    || rustydream_game_aot_s27::GENERATED
    || rustydream_game_aot_s28::GENERATED
    || rustydream_game_aot_s29::GENERATED
    || rustydream_game_aot_s30::GENERATED
    || rustydream_game_aot_s31::GENERATED
    || rustydream_game_aot_s32::GENERATED
    || rustydream_game_aot_s33::GENERATED
    || rustydream_game_aot_s34::GENERATED
    || rustydream_game_aot_s35::GENERATED
    || rustydream_game_aot_s36::GENERATED
    || rustydream_game_aot_s37::GENERATED
    || rustydream_game_aot_s38::GENERATED
    || rustydream_game_aot_s39::GENERATED
    || rustydream_game_aot_s40::GENERATED
    || rustydream_game_aot_s41::GENERATED
    || rustydream_game_aot_s42::GENERATED
    || rustydream_game_aot_s43::GENERATED
    || rustydream_game_aot_s44::GENERATED
    || rustydream_game_aot_s45::GENERATED
    || rustydream_game_aot_s46::GENERATED
    || rustydream_game_aot_s47::GENERATED
    || rustydream_game_aot_s48::GENERATED
    || rustydream_game_aot_s49::GENERATED
    || rustydream_game_aot_s50::GENERATED
    || rustydream_game_aot_s51::GENERATED
    || rustydream_game_aot_s52::GENERATED
    || rustydream_game_aot_s53::GENERATED
    || rustydream_game_aot_s54::GENERATED
    || rustydream_game_aot_s55::GENERATED
    || rustydream_game_aot_s56::GENERATED
    || rustydream_game_aot_s57::GENERATED
    || rustydream_game_aot_s58::GENERATED
    || rustydream_game_aot_s59::GENERATED
    || rustydream_game_aot_s60::GENERATED
    || rustydream_game_aot_s61::GENERATED
    || rustydream_game_aot_s62::GENERATED
    || rustydream_game_aot_s63::GENERATED;
