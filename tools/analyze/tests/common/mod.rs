//! The tests' front end, set up exactly as the shipped binary sets it up (`dmbc`'s `main_inner`): dmbc's analysis provider and native
//! DreamChecker are registered, and `DQ_ANALYZE_PARSE` is left as the environment has it. With it unset (every build tool, CI and
//! `check_ratchets.sh` run) the model comes from dreammaker's parse, so the fixtures are judged on the parse the ratchets use.
//! Each test calls [`production_parse`] before it builds a model; the registration happens once per process.

use std::sync::Once;

static ONCE: Once = Once::new();

/// Registers the front ends the compiler binary registers at startup, and nothing else.
pub fn production_parse() {
    ONCE.call_once(|| {
        dmbc::analysis_tree::register_analysis_provider();
        // `analyze dreamchecker` runs on the compiler front end's tree, as in the shipped binary.
        dmbc::dreamchecker_input::register_native_checker();
    });
}
