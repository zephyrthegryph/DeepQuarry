//! The host conformance corpus: snippets whose answer depends on the world host (turfs, the map, files, icons,
//! matrices, builtin variables, `ref()` of host values), run on this world exactly as `rustydream_bvm::conformance`
//! runs the language corpus on its memory host. The corpus is `runtime/conformance/host/` (with a small map,
//! `conf_map.dmm`); the golden transcript `runtime/conformance/host_golden.txt` comes from DreamDaemon
//! (`bash runtime/tools/conformance_golden.sh --host`).

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use crate::run::Runner;
use crate::world::World;

/// `runtime/conformance/host`.
pub fn host_corpus_dir() -> std::path::PathBuf {
    rustydream_bvm::conformance::conformance_dir().join("host")
}

/// Boot `dmb` (its `world/New()` runs the driver) on this world and return the transcript its `world.log` holds.
pub fn run_world(dmb: &Path) -> Result<Vec<String>, String> {
    let image = Arc::new(rustydream_image::open::open(dmb).map(|(i, _)| i).map_err(|e| e.to_string())?);
    let mut world = World::from_image(image.clone());
    world.rsc_path = Some(dmb.with_extension("rsc"));
    world.echo_log = std::env::var_os("BWORLD_CONF_ECHO").is_some();
    world.log_capture = Some(Vec::new());
    let vm = rustydream_bvm::Vm::new(image);
    let mut runner = Runner::new(vm, world);
    let _ = runner.boot(Some(Duration::from_secs(120)), None, false, |_| {});
    let log = runner.world.log_capture.take().unwrap_or_default().join("\n");
    rustydream_bvm::conformance::extract_transcript(&log).ok_or_else(|| format!("no transcript in the world log:\n{log}"))
}
