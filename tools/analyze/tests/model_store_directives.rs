//! A body edit in a file that holds preprocessor directives is spliced like any other (the file parsed alone, from the macro state at
//! its start), and the model it gives is byte for byte the model a full parse gives; an edit that changes a directive is a full parse.
//! This runs the model store's own front end (dreammaker's parse, the one the store splices), not the compiler's.

use std::path::{Path, PathBuf};

use dq_analyze::run::{Engine, Options};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().to_path_buf()
}

/// The model of `root` (bincode of its object tree) and how the store made it.
fn model(root: &Path, store: bool) -> (Vec<u8>, String) {
    if store {
        std::env::remove_var("DQ_MODEL_STORE");
    } else {
        std::env::set_var("DQ_MODEL_STORE", "off");
    }
    let opts = Options { root: root.to_path_buf(), lints: vec!["sem/keys".to_string()], scopes_from: Some(repo_root()), ..Default::default() };
    let engine = Engine::new(dq_analyze::run::registry(), opts).expect("engine");
    let bytes = dq_analyze::sem::sem_for(&engine.tree).map(|sem| bincode::serialize(&sem.objtree).expect("serialize")).unwrap_or_default();
    let outcome = dq_analyze::sem::model_store::last_outcome();
    // The store writes its base on a side thread.
    dq_analyze::sem::model_store::finish();
    std::env::remove_var("DQ_MODEL_STORE");
    (bytes, outcome)
}

const DEFINES: &str = "#define GREETING \"hello\"
#define TWICE(x) ((x) * 2)
/proc/greet()
\treturn GREETING
#ifdef GREETING
/proc/doubled(n)
\treturn TWICE(n)
#else
/proc/doubled(n)
\treturn n
#endif
#undef TWICE
";

const LATER: &str = "/proc/later()
\treturn GREETING
";

#[test]
fn directive_file_edits_splice_exactly_or_parse_whole() {
    let base = repo_root().join("data").join(format!("test-model-directives-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("tree");
    std::fs::create_dir_all(root.join("code")).unwrap();
    std::fs::create_dir_all(root.join("tools/ci")).unwrap();
    std::fs::copy(repo_root().join("tools/ci/lint_scopes.toml"), root.join("tools/ci/lint_scopes.toml")).unwrap();
    std::fs::write(root.join("code/a.dm"), DEFINES).unwrap();
    std::fs::write(root.join("code/b.dm"), LATER).unwrap();
    // More files after them than the tail holds (`model_store::TAIL_MAX`): a.dm is outside the tail, where a changed directive is a
    // full parse (tests/model_store_tail.rs covers the tail).
    let mut dme = String::from("#include \"code/a.dm\"\n#include \"code/b.dm\"\n");
    for i in 0..dq_analyze::sem::model_store::TAIL_MAX + 4 {
        std::fs::write(root.join(format!("code/fill_{i:03}.dm")), format!("/proc/fill_{i}()\n\treturn {i}\n")).unwrap();
        dme.push_str(&format!("#include \"code/fill_{i:03}.dm\"\n"));
    }
    std::fs::write(root.join("deepquarry.dme"), dme).unwrap();
    std::env::set_var("DQ_ANALYZE_CACHE", base.join("cache"));
    std::env::set_var("DQ_ANALYZE_SHARED_CACHE", "off");
    std::env::set_var("DQ_WALK_CACHE", "off");

    let (_, first) = model(&root, true);
    assert!(first.starts_with("full"), "the first model is a full parse: {first}");

    // (edit applied to a.dm, expected outcome prefix)
    let cases: [(&str, fn(&str) -> String, &str); 5] = [
        ("a body edit", |t| t.replace("return GREETING", "return GREETING + \"!\""), "reused"),
        ("an edit inside #ifdef", |t| t.replace("return TWICE(n)", "return TWICE(n) + 1"), "reused"),
        ("an edit inside #else", |t| t.replace("\treturn n\n", "\treturn -n\n"), "reused"),
        ("a #define value", |t| t.replace("\"hello\"", "\"goodbye\""), "full"),
        ("an added #undef", |t| format!("{t}#undef GREETING\n"), "full"),
    ];
    let mut text = DEFINES.to_string();
    for (what, edit, want) in cases {
        let edited = edit(&text);
        assert_ne!(edited, text, "{what}: the edit applies");
        text = edited;
        std::fs::write(root.join("code/a.dm"), &text).unwrap();
        let (stored, outcome) = model(&root, true);
        assert!(outcome.starts_with(want), "{what}: expected {want}, the store did {outcome}");
        let (full, _) = model(&root, false);
        assert!(!full.is_empty(), "{what}: a model");
        assert!(stored == full, "{what}: the stored model differs from a full parse ({} vs {} bytes)", stored.len(), full.len());
    }
    let _ = std::fs::remove_dir_all(&base);
}
