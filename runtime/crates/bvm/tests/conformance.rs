//! The differential corpus: every snippet of `runtime/conformance/snippets` must produce the output
//! DreamDaemon produced (`runtime/conformance/golden.txt`), or be listed in `known_differences.md`.
//! Regenerate the golden file with `bash runtime/tools/conformance_golden.sh` (needs BYOND's dd.exe).
//! This test needs `dmbc` (set `DMBC_BIN` or have one under `E:/fluff-cache/dmb-bin/v/`).

use rustydream_bvm::conformance as c;

#[test]
fn corpus_matches_golden_or_is_known() {
    let dir = c::conformance_dir();
    let golden_text = std::fs::read_to_string(dir.join("golden.txt")).expect("golden.txt (run conformance_golden.sh)");
    let golden_lines: Vec<String> = golden_text.lines().map(str::to_string).collect();
    let golden = c::parse(&golden_lines);

    let snippets = c::collect(&dir.join("snippets"));
    let names: Vec<&str> = snippets.iter().map(|s| s.name.as_str()).collect();
    let stale: Vec<&&str> = names.iter().filter(|n| !golden.contains_key(**n)).collect();
    assert!(stale.is_empty(), "golden.txt has no entry for {stale:?}: regenerate it with runtime/tools/conformance_golden.sh");
    let gone: Vec<&String> = golden.keys().filter(|k| !names.contains(&k.as_str())).collect();
    assert!(gone.is_empty(), "golden.txt has entries for deleted snippets {gone:?}");

    let out = std::env::temp_dir().join(format!("bvm-conformance-{}", std::process::id()));
    let dmb = c::build(&dir.join("snippets"), &out).unwrap_or_else(|e| panic!("{e}"));
    let got_lines = c::run_bvm(&dmb).unwrap_or_else(|e| panic!("{e}"));
    let _ = std::fs::remove_dir_all(&out);
    let got = c::parse(&got_lines);

    let known = c::known_differences(&std::fs::read_to_string(dir.join("known_differences.md")).unwrap_or_default());
    let diffs = c::diff(&golden, &got);
    let mut report = String::new();
    for d in &diffs {
        if !known.contains(&d.name) {
            report.push_str(&format!("## {}\n  DreamDaemon: {:?}\n  bvm:         {:?}\n", d.name, d.golden, d.got));
        }
    }
    let fixed: Vec<&String> = known.iter().filter(|k| !diffs.iter().any(|d| &d.name == *k)).collect();
    assert!(report.is_empty(), "{} snippets differ from DreamDaemon and are not in known_differences.md:\n{report}", report.matches("## ").count());
    assert!(fixed.is_empty(), "known_differences.md lists snippets that now match; remove them: {fixed:?}");
}

#[test]
fn transcript_helpers() {
    let log = "junk\n# byond 1.2\n=== a\n1\n=== end\n=== b\nruntime error: x\nproc name: p (/proc/p)\n=== end\n# end\nmore";
    let t = c::extract_transcript(log).unwrap();
    assert_eq!(t.first().unwrap(), "# byond 1.2");
    assert_eq!(t.last().unwrap(), "# end");
    let p = c::parse(&t);
    assert_eq!(p["a"], vec!["1"]);
    assert_eq!(p["b"], vec!["runtime error: x"]);
    let mut q = p.clone();
    q.insert("a".into(), vec!["2".into()]);
    let d = c::diff(&p, &q);
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].name, "a");
    assert_eq!(c::known_differences("# t\n## a\ntext\n## b\n"), vec!["a", "b"]);
}
