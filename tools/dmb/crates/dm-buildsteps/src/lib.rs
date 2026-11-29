//! The build tool's pre-compile steps inside the compiler binary (`dmbc steps ...`): one process and one view of the file tree
//! instead of a Python start and a directory walk per step, and work proportional to what changed (per-file facts kept by stat).
//!
//! * `manifest`: `deepquarry.dme`, the test tree's include lists and the mapping manifest (formerly tools/build/gen_dme.py,
//!   gen_test_includes.py and gen_mapping_dme.py, whose output this reproduces byte for byte).
//! * `validate`: every `.dm` file under `code/` is reachable from the manifest (formerly the build tool's validate-dme).
//! * `icons`: the icon repack (formerly tools/dq_icons/build_step.py): stale or corrupt outputs regenerated with a pinned encoder.

#[cfg(test)]
#[path = "../../../shared/test_scratch.rs"]
mod test_scratch;

pub mod census;
pub mod cli;
pub mod dme;
pub mod glob;
pub mod icons;
pub mod ignored;
pub mod mapping;
pub mod png;
pub mod py;
pub mod repack;
pub mod store;
pub mod tree;
pub mod validate;

/// `DQ_STEPS_TRACE=1`: phase timings on stderr.
pub fn trace(what: &str, since: std::time::Instant) {
    if std::env::var_os("DQ_STEPS_TRACE").is_some() {
        eprintln!("steps trace: {what} at {} us", since.elapsed().as_micros());
    }
}
