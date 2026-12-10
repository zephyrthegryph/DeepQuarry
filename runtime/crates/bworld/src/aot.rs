//! Installing the generated native bodies (`runtime/docs/aot.md`): a binary built with the `aot` feature registers
//! `rustydream_game_aot::world_entries` ([`register`]) before it makes a `Runner`, and `Runner::new` installs every registered
//! body whose shape matches a proc of the image (as `BWORLD_AOT` selects) and prints one summary line; with nothing registered
//! nothing is installed and every proc is interpreted. The bodies live in `game-aot`'s shard crates, which depend on this one
//! (each instantiates its bodies for [`World`](crate::World)), so this crate names them only through the registered function.

use rustydream_bvm::Vm;
use rustydream_bvm::aot::Entry;

static ENTRIES: std::sync::OnceLock<fn() -> Vec<Entry<crate::World>>> = std::sync::OnceLock::new();

/// Register the generated bodies (`rustydream_game_aot::world_entries`): the examples call it with the `aot` feature. A second
/// registration is ignored.
pub fn register(entries: fn() -> Vec<Entry<crate::World>>) {
    let _ = ENTRIES.set(entries);
}

/// Install the registered bodies into `vm` (no-op when none were registered).
pub fn install(vm: &mut Vm) -> Option<rustydream_bvm::aot::AotReport> {
    let entries = ENTRIES.get()?();
    if entries.is_empty() {
        eprintln!("[aot] this server was built with no generated bodies (run runtime/tools/aot_build.sh)");
        return None;
    }
    let report = vm.install_aot(&entries, &rustydream_bvm::aot::Select::from_env());
    eprintln!("[aot] {}", report.summary());
    for s in report.stale.iter().take(20) {
        eprintln!("[aot] {s}");
    }
    if report.stale.len() > 20 {
        eprintln!("[aot] ... {} more stale", report.stale.len() - 20);
    }
    Some(report)
}
