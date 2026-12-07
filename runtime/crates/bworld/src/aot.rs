//! Installing the generated native bodies (`runtime/docs/aot.md`): with the `aot` feature, `Runner::new` installs every body of
//! `game-aot` whose shape matches a proc of the image (as `BWORLD_AOT` selects) and prints one summary line; without the
//! feature nothing is installed and every proc is interpreted.

use rustydream_bvm::Vm;

/// Install the bodies of `game-aot` into `vm` (no-op without the `aot` feature).
#[cfg(feature = "aot")]
pub fn install(vm: &mut Vm) -> Option<rustydream_bvm::aot::AotReport> {
    let entries = rustydream_game_aot::entries::<crate::World>();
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

#[cfg(not(feature = "aot"))]
pub fn install(vm: &mut Vm) -> Option<rustydream_bvm::aot::AotReport> {
    let _ = vm;
    None
}
