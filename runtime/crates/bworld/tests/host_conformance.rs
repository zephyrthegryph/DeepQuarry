//! The host corpus: every snippet of `runtime/conformance/host` must produce, on this world, the output DreamDaemon
//! produced (`runtime/conformance/host_golden.txt`), or be listed in `host_known_differences.md`.
//! Regenerate the golden file with `bash runtime/tools/conformance_golden.sh --host` (needs BYOND's dd.exe).
//! Needs `dmbc` (set `DMBC_BIN` or have one under `E:/fluff-cache/dmb-bin/v/`).

use rustydream_bvm::conformance as c;

#[test]
fn host_corpus_matches_golden_or_is_known() {
    let dir = c::conformance_dir();
    let golden_text = std::fs::read_to_string(dir.join("host_golden.txt")).expect("host_golden.txt (run conformance_golden.sh --host)");
    let golden_lines: Vec<String> = golden_text.lines().map(str::to_string).collect();
    let golden = c::parse(&golden_lines);

    let snippets = c::collect(&dir.join("host"));
    let names: Vec<&str> = snippets.iter().map(|s| s.name.as_str()).collect();
    let stale: Vec<&&str> = names.iter().filter(|n| !golden.contains_key(**n)).collect();
    assert!(stale.is_empty(), "host_golden.txt has no entry for {stale:?}: regenerate it with conformance_golden.sh --host");

    let out = std::env::temp_dir().join(format!("bworld-host-conformance-{}", std::process::id()));
    let dmb = c::build(&dir.join("host"), &out).unwrap_or_else(|e| panic!("{e}"));
    let got_lines = rustydream_bworld::conformance::run_world(&dmb).unwrap_or_else(|e| panic!("{e}"));
    let _ = std::fs::remove_dir_all(&out);
    let got = c::parse(&got_lines);

    let known = c::known_differences(&std::fs::read_to_string(dir.join("host_known_differences.md")).unwrap_or_default());
    let diffs = c::diff(&golden, &got);
    let mut report = String::new();
    for d in &diffs {
        if !known.contains(&d.name) {
            report.push_str(&format!("## {}\n  DreamDaemon: {:?}\n  bworld:      {:?}\n", d.name, d.golden, d.got));
        }
    }
    let fixed: Vec<&String> = known.iter().filter(|k| !diffs.iter().any(|d| &d.name == *k)).collect();
    assert!(report.is_empty(), "{} host snippets differ from DreamDaemon and are not in host_known_differences.md:\n{report}", report.matches("## ").count());
    assert!(fixed.is_empty(), "host_known_differences.md lists snippets that now match; remove them: {fixed:?}");
}
