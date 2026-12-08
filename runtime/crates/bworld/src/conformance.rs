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
    let image = Arc::new(
        rustydream_image::open::open(dmb)
            .map(|(i, _)| i)
            .map_err(|e| e.to_string())?,
    );
    let mut world = World::from_image(image.clone());
    world.rsc_path = Some(dmb.with_extension("rsc"));
    world.echo_log = std::env::var_os("BWORLD_CONF_ECHO").is_some();
    world.log_capture = Some(Vec::new());
    let vm = rustydream_bvm::Vm::new(image);
    let mut runner = Runner::new(vm, world);
    // `BWORLD_CONF_CAP_S`: the run's wall-clock cap (default 120 s; the micro-benchmark, `runtime/tools/bench_micro.sh`, sets
    // more). Capped at 600 s: no run of ours goes past 10 minutes.
    let cap = std::env::var("BWORLD_CONF_CAP_S").ok().and_then(|s| s.parse::<u64>().ok()).unwrap_or(120).min(600);
    // `BWORLD_PCSAMPLE=<ms>` samples the run, as it does a boot (`pcsample.rs`).
    let sampler = crate::pcsample::from_env();
    let _ = runner.boot(Some(Duration::from_secs(cap)), None, false, |_| {});
    if let Some(s) = sampler {
        s.finish();
    }
    // `BWORLD_AOT_TRACE=1`: the generated bodies' frame switches by kind (`runtime/docs/aot.md`).
    if std::env::var_os("BWORLD_AOT_TRACE").is_some() && runner.vm.aot_entered() > 0 {
        eprintln!("[aot] {} frames entered a generated body", runner.vm.aot_entered());
        for l in runner.vm.aot_transitions().lines() {
            eprintln!("[aot] transitions {l}");
        }
    }
    let log = runner
        .world
        .log_capture
        .take()
        .unwrap_or_default()
        .join("\n");
    rustydream_bvm::conformance::extract_transcript(&log)
        .ok_or_else(|| format!("no transcript in the world log:\n{log}"))
}

/// Run the corpus `runtime/conformance/<corpus>` on this world and compare it with `<corpus>_golden.txt`: the error lists
/// every snippet that differs and is not in `<corpus>_known_differences.md`, every listed snippet that now matches, and
/// every snippet the golden file has no entry for. Used by the `host_conformance` and `sight_conformance` tests.
pub fn check_corpus(corpus: &str) -> Result<(), String> {
    use rustydream_bvm::conformance as c;
    let dir = c::conformance_dir();
    let golden_text = std::fs::read_to_string(dir.join(format!("{corpus}_golden.txt")))
        .map_err(|e| format!("{corpus}_golden.txt: {e} (run conformance_golden.sh --{corpus})"))?;
    let golden_lines: Vec<String> = golden_text.lines().map(str::to_string).collect();
    let golden = c::parse(&golden_lines);

    let snippets = c::collect(&dir.join(corpus));
    let stale: Vec<&str> = snippets
        .iter()
        .map(|s| s.name.as_str())
        .filter(|n| !golden.contains_key(*n))
        .collect();
    if !stale.is_empty() {
        return Err(format!(
            "{corpus}_golden.txt has no entry for {stale:?}: regenerate it with conformance_golden.sh --{corpus}"
        ));
    }

    let out = std::env::temp_dir().join(format!(
        "bworld-{corpus}-conformance-{}",
        std::process::id()
    ));
    let dmb = c::build(&dir.join(corpus), &out)?;
    let got_lines = run_world(&dmb);
    let _ = std::fs::remove_dir_all(&out);
    let got = c::parse(&got_lines?);

    let known = c::known_differences(
        &std::fs::read_to_string(dir.join(format!("{corpus}_known_differences.md")))
            .unwrap_or_default(),
    );
    let diffs = c::diff(&golden, &got);
    let mut report = String::new();
    for d in diffs.iter().filter(|d| !known.contains(&d.name)) {
        report.push_str(&format!(
            "## {}\n  DreamDaemon: {:?}\n  bworld:      {:?}\n",
            d.name, d.golden, d.got
        ));
    }
    if !report.is_empty() {
        return Err(format!(
            "{} {corpus} snippets differ from DreamDaemon and are not in {corpus}_known_differences.md:\n{report}",
            report.matches("## ").count()
        ));
    }
    let fixed: Vec<&String> = known
        .iter()
        .filter(|k| !diffs.iter().any(|d| &d.name == *k))
        .collect();
    if !fixed.is_empty() {
        return Err(format!(
            "{corpus}_known_differences.md lists snippets that now match; remove them: {fixed:?}"
        ));
    }
    Ok(())
}
