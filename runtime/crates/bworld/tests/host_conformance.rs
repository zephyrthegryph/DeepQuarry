//! The host corpus: every snippet of `runtime/conformance/host` must produce, on this world, the output DreamDaemon
//! produced (`runtime/conformance/host_golden.txt`), or be listed in `host_known_differences.md`.
//! Regenerate the golden file with `bash runtime/tools/conformance_golden.sh --host` (needs BYOND's dd.exe).
//! Needs `dmbc` (set `DMBC_BIN` or have one under `E:/fluff-cache/dmb-bin/v/`).

#[test]
fn host_corpus_matches_golden_or_is_known() {
    rustydream_bworld::conformance::check_corpus("host").unwrap_or_else(|e| panic!("{e}"));
}
