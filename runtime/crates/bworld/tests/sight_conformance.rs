//! The sight corpus: every snippet of `runtime/conformance/sight` (`view`, `oview`, `viewers`, `oviewers`, `hearers`,
//! `ohearers`, `range`, `orange` on walls, darkness, lights, invisibility and blindness) must produce, on this world, the
//! output DreamDaemon produced (`runtime/conformance/sight_golden.txt`), or be listed in `sight_known_differences.md`.
//! Regenerate the golden file with `bash runtime/tools/conformance_golden.sh --sight` (needs BYOND's dd.exe).
//! Needs `dmbc` (set `DMBC_BIN` or have one under `E:/fluff-cache/dmb-bin/v/`).

#[test]
fn sight_corpus_matches_golden_or_is_known() {
    rustydream_bworld::conformance::check_corpus("sight").unwrap_or_else(|e| panic!("{e}"));
}
