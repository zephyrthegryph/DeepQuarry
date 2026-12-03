//! The tail of the include order (`model_store::TAIL_MAX` files at the end, where `deepquarry.dme` puts the generated files): a tail
//! file whose `#define`s change (the change graph's keys renumbered by `analyze gen plans`) is parsed again with every tail file after
//! it, from the macro state at its start, instead of the whole tree; the model is the model a full parse gives at every step, while the
//! tail differs from the stored base and after it returns to it. This runs the model store's own front end (dreammaker's parse).

use std::path::{Path, PathBuf};

use dq_analyze::run::{Engine, Options};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().to_path_buf()
}

/// The model of `root` with every symbol id cleared, and how the store made it.
fn model(root: &Path, store: bool) -> (Vec<u8>, String) {
    if store {
        std::env::remove_var("DQ_MODEL_STORE");
    } else {
        std::env::set_var("DQ_MODEL_STORE", "off");
    }
    let opts = Options { root: root.to_path_buf(), lints: vec!["sem/keys".to_string()], scopes_from: Some(repo_root()), ..Default::default() };
    let engine = Engine::new(dq_analyze::run::registry(), opts).expect("engine");
    let bytes = dq_analyze::sem::sem_for(&engine.tree)
        .map(|sem| {
            let mut copy: dreammaker::objtree::ObjectTree = bincode::deserialize(&bincode::serialize(&sem.objtree).expect("serialize")).expect("deserialize");
            copy.clear_symbol_ids();
            bincode::serialize(&copy).expect("serialize")
        })
        .unwrap_or_default();
    let outcome = dq_analyze::sem::model_store::last_outcome();
    dq_analyze::sem::model_store::finish();
    std::env::remove_var("DQ_MODEL_STORE");
    (bytes, outcome)
}

/// A generated-like file of keys and a proc per key (`chunks` procs: a key set that grows adds one).
fn keys_file(names: &[&str], chunks: usize) -> String {
    let mut s = String::new();
    for (i, n) in names.iter().enumerate() {
        s.push_str(&format!("#define GK_{} {}\n", n, i + 1));
    }
    for c in 0..chunks {
        s.push_str(&format!("/proc/gk_chunk_{c}()\n\treturn list({})\n", names.iter().map(|n| format!("GK_{n}")).collect::<Vec<_>>().join(", ")));
    }
    s
}

const LATER: &str = "/proc/reads_a_key()
\treturn GK_B
";

#[test]
fn tail_directive_changes_parse_the_tail_like_a_full_parse() {
    let base = repo_root().join("data").join(format!("test-model-tail-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("tree");
    std::fs::create_dir_all(root.join("code/gen")).unwrap();
    std::fs::create_dir_all(root.join("tools/ci")).unwrap();
    std::fs::copy(repo_root().join("tools/ci/lint_scopes.toml"), root.join("tools/ci/lint_scopes.toml")).unwrap();
    // More files than the tail holds, then the tail: one file holding an #include (the tail starts after it), the keys, a file reading them.
    let mut dme = String::new();
    for i in 0..dq_analyze::sem::model_store::TAIL_MAX + 4 {
        std::fs::write(root.join(format!("code/fill_{i:03}.dm")), format!("/proc/fill_{i}()\n\treturn {i}\n")).unwrap();
        dme.push_str(&format!("#include \"code/fill_{i:03}.dm\"\n"));
    }
    std::fs::write(root.join("code/holder.dm"), "#include \"inner.dm\"\n").unwrap();
    std::fs::write(root.join("code/inner.dm"), "/proc/inner()\n\treturn 0\n").unwrap();
    std::fs::write(root.join("code/gen/keys.dm"), keys_file(&["A", "B"], 1)).unwrap();
    std::fs::write(root.join("code/gen/later.dm"), LATER).unwrap();
    dme.push_str("#include \"code/holder.dm\"\n#include \"code/gen/keys.dm\"\n#include \"code/gen/later.dm\"\n");
    std::fs::write(root.join("deepquarry.dme"), dme).unwrap();
    std::env::set_var("DQ_ANALYZE_CACHE", base.join("cache"));
    std::env::set_var("DQ_ANALYZE_SHARED_CACHE", "off");
    std::env::set_var("DQ_WALK_CACHE", "off");

    let (_, first) = model(&root, true);
    assert!(first.starts_with("full"), "the first model is a full parse: {first}");

    // (what, keys.dm, later.dm, a filler's body, expected outcome prefix)
    let steps: [(&str, String, &str, &str, &str); 7] = [
        ("a key added: every key after it renumbered", keys_file(&["A", "AA", "B"], 1), LATER, "1", "reused"),
        ("the same tail again", keys_file(&["A", "AA", "B"], 1), LATER, "1", "reused"),
        ("a tail file after the keys edited while they differ from the base", keys_file(&["A", "AA", "B"], 1), "/proc/reads_a_key()\n\treturn GK_B + GK_AA\n", "1", "reused"),
        ("a file before the tail edited while the tail differs", keys_file(&["A", "AA", "B"], 1), "/proc/reads_a_key()\n\treturn GK_B + GK_AA\n", "100", "reused"),
        ("more keys: a chunk proc added", keys_file(&["A", "AA", "B", "C"], 2), "/proc/reads_a_key()\n\treturn GK_B + GK_AA\n", "100", "reused"),
        ("the keys back to the base's", keys_file(&["A", "B"], 1), LATER, "100", "reused"),
        ("a key removed", keys_file(&["B"], 1), LATER, "100", "reused"),
    ];
    for (what, keys, later, fill, want) in steps {
        std::fs::write(root.join("code/gen/keys.dm"), &keys).unwrap();
        std::fs::write(root.join("code/gen/later.dm"), later).unwrap();
        std::fs::write(root.join("code/fill_000.dm"), format!("/proc/fill_0()\n\treturn {fill}\n")).unwrap();
        let (stored, outcome) = model(&root, true);
        assert!(outcome.starts_with(want), "{what}: expected {want}, the store did {outcome}");
        let (full, _) = model(&root, false);
        assert!(!full.is_empty(), "{what}: a model");
        assert!(stored == full, "{what}: the stored model differs from a full parse ({} vs {} bytes)", stored.len(), full.len());
    }
    let _ = std::fs::remove_dir_all(&base);
}
