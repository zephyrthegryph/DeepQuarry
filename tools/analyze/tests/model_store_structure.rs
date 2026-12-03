//! An edit that adds, removes or moves a proc entry only its own file defines is spliced (the file parsed alone, its entries put where a
//! parse makes them), and the model it gives is the model a full parse gives, up to the symbol ids of the new declarations (nothing reads
//! them). An edit the splice cannot place (a new type, a new var, a definition added to a proc another file defines too) is a full parse.
//! A type's location follows the edited file's own mentions. This runs the model store's own front end (dreammaker's parse).

use std::path::{Path, PathBuf};

use dq_analyze::run::{Engine, Options};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().to_path_buf()
}

/// The model of `root` with every symbol id cleared (bincode of its object tree), and how the store made it.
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
    // The store writes its base on a side thread.
    dq_analyze::sem::model_store::finish();
    std::env::remove_var("DQ_MODEL_STORE");
    (bytes, outcome)
}

const A: &str = "/obj/thing
\tvar/x = 1

/obj/thing/proc/first()
\treturn 1

/obj/thing/proc/second()
\treturn 2

/obj/thing/proc/shared()
\treturn 3

/proc/global_one()
\treturn 1
";

const B: &str = "/obj/thing/shared()
\treturn ..() + 1

/obj/late/proc/x()
\treturn 4
";

/// A tree of a.dm, b.dm and more files than the tail holds after them (so a.dm is an ordinary file).
fn make_tree(base: &Path) -> PathBuf {
    let root = base.join("tree");
    std::fs::create_dir_all(root.join("code")).unwrap();
    std::fs::create_dir_all(root.join("tools/ci")).unwrap();
    std::fs::copy(repo_root().join("tools/ci/lint_scopes.toml"), root.join("tools/ci/lint_scopes.toml")).unwrap();
    std::fs::write(root.join("code/a.dm"), A).unwrap();
    std::fs::write(root.join("code/b.dm"), B).unwrap();
    let mut dme = String::from("#include \"code/a.dm\"\n#include \"code/b.dm\"\n");
    for i in 0..dq_analyze::sem::model_store::TAIL_MAX + 4 {
        std::fs::write(root.join(format!("code/fill_{i:03}.dm")), format!("/proc/fill_{i}()\n\treturn {i}\n")).unwrap();
        dme.push_str(&format!("#include \"code/fill_{i:03}.dm\"\n"));
    }
    std::fs::write(root.join("deepquarry.dme"), dme).unwrap();
    root
}

#[test]
fn proc_entries_of_one_file_splice_like_a_full_parse() {
    let base = repo_root().join("data").join(format!("test-model-structure-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = make_tree(&base);
    std::env::set_var("DQ_ANALYZE_CACHE", base.join("cache"));
    std::env::set_var("DQ_ANALYZE_SHARED_CACHE", "off");
    std::env::set_var("DQ_WALK_CACHE", "off");

    let (_, first) = model(&root, true);
    assert!(first.starts_with("full"), "the first model is a full parse: {first}");

    // (what, edit to a.dm, expected outcome prefix). Each edit applies to the text the last one left.
    // Every model is the stored base brought up to the tree: a full parse makes a new base, a splice leaves the base as it was.
    let cases: [(&str, fn(&str) -> String, &str); 14] = [
        ("a proc added between two", |t| t.replace("/obj/thing/proc/second()", "/obj/thing/proc/middle()\n\treturn 15\n\n/obj/thing/proc/second()"), "reused"),
        ("a global proc added", |t| format!("{t}\n/proc/global_two(a, b)\n\treturn a + b\n"), "reused"),
        ("an override of a builtin proc added", |t| format!("{t}\n/obj/thing/New()\n\t..()\n\tx = 2\n"), "reused"),
        ("a proc removed", |t| t.replace("/obj/thing/proc/second()\n\treturn 2\n", ""), "reused"),
        ("two procs swapped", |t| t.replace("/obj/thing/proc/first()\n\treturn 1\n\n/obj/thing/proc/middle()\n\treturn 15\n", "/obj/thing/proc/middle()\n\treturn 15\n\n/obj/thing/proc/first()\n\treturn 1\n"), "reused"),
        ("a parameter added to a proc of its own", |t| t.replace("/proc/global_two(a, b)", "/proc/global_two(a, b, c)"), "reused"),
        ("a proc of another type, which moves that type's location here", |t| format!("{t}\n/obj/late/proc/y()\n\treturn 5\n"), "reused"),
        ("a type with procs only added (a unit test's shape)", |t| format!("{t}\n/// A probe.\n/obj/thing/probe\n\n/obj/thing/probe/proc/run_probe()\n\treturn 7\n"), "reused"),
        ("a new top-level type and a type under it, made by one proc", |t| format!("{t}\n/probe_root/deeper/proc/hello()\n\treturn 1\n"), "reused"),
        ("a new var (the base now holds the moved location)", |t| format!("{t}\n/obj/thing/var/y = 3\n"), "full"),
        ("that proc removed again (the type's location must come from another file)", |t| t.replace("\n/obj/late/proc/y()\n\treturn 5\n", ""), "full"),
        ("a type removed", |t| t.replace("\n/// A probe.\n/obj/thing/probe\n\n/obj/thing/probe/proc/run_probe()\n\treturn 7\n", ""), "full"),
        ("a second definition of a proc b.dm defines too", |t| format!("{t}\n/obj/thing/shared()\n\treturn 9\n"), "full"),
        ("a new type", |t| format!("{t}\n/obj/thing/sub\n\tname = \"sub\"\n"), "full"),
    ];
    let mut text = A.to_string();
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
    // A later body edit splices again.
    text = text.replace("return 15", "return 16");
    std::fs::write(root.join("code/a.dm"), &text).unwrap();
    let (stored, outcome) = model(&root, true);
    assert!(outcome.starts_with("reused"), "a body edit after: the store did {outcome}");
    let (full, _) = model(&root, false);
    assert!(stored == full, "a body edit after: the stored model differs from a full parse");
    let _ = std::fs::remove_dir_all(&base);
}
