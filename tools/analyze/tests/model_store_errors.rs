//! A parse error follows its file's content through the model store: an edit that fixes a file's parse error drops the error from the
//! model the store updates (no full parse, no cache cleared), and an edit that adds one brings it in. The model's errors are the base's
//! for the files the base reflects and each patch's for a patched file (`model_store::Patch`).

use std::path::{Path, PathBuf};

use analyze_core::run::{Engine, Options};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().to_path_buf()
}

/// The parse errors of the model of `root`, and how the store made it.
fn errors(root: &Path) -> (Vec<String>, String) {
    std::env::remove_var("MODEL_STORE");
    let opts = Options { root: root.to_path_buf(), lints: vec!["sem/keys".to_string()], scopes_from: Some(repo_root()), ..Default::default() };
    let engine = Engine::new(analyze_core::run::registry(), opts).expect("engine");
    let errors = analyze_core::sem::sem_for(&engine.tree).map(|sem| sem.errors.clone()).unwrap_or_default();
    let outcome = analyze_core::sem::model_store::last_outcome();
    // The store writes its base on a side thread.
    analyze_core::sem::model_store::finish();
    (errors, outcome)
}

const CLEAN: &str = "/obj/thing
\tvar/x = 1

/obj/thing/proc/first()
\treturn 1

/obj/thing/proc/second()
\treturn 2
";

/// The same file with a body that does not parse.
fn broken(text: &str) -> String {
    text.replace("/obj/thing/proc/second()\n\treturn 2\n", "/obj/thing/proc/second()\n\treturn (2 +\n")
}

/// A tree of a.dm and more files than the tail holds after it (so a.dm is an ordinary file).
fn make_tree(base: &Path, a: &str) -> PathBuf {
    let root = base.join("tree");
    std::fs::create_dir_all(root.join("code")).unwrap();
    std::fs::create_dir_all(root.join("tools/ci")).unwrap();
    std::fs::copy(repo_root().join("tools/ci/lint_scopes.toml"), root.join("tools/ci/lint_scopes.toml")).unwrap();
    std::fs::write(root.join("code/a.dm"), a).unwrap();
    let mut dme = String::from("#include \"code/a.dm\"\n");
    for i in 0..analyze_core::sem::model_store::TAIL_MAX + 4 {
        std::fs::write(root.join(format!("code/fill_{i:03}.dm")), format!("/proc/fill_{i}()\n\treturn {i}\n")).unwrap();
        dme.push_str(&format!("#include \"code/fill_{i:03}.dm\"\n"));
    }
    std::fs::write(root.join("fluffstation.dme"), dme).unwrap();
    root
}

fn in_a(errors: &[String]) -> usize {
    errors.iter().filter(|e| e.replace('\\', "/").contains("code/a.dm:")).count()
}

#[test]
fn a_fixed_parse_error_leaves_the_updated_model() {
    let base = repo_root().join("data").join(format!("test-model-errors-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    // The base itself holds the error (the case that kept it: a full parse of the broken file, then the fix spliced on).
    let root = make_tree(&base, &broken(CLEAN));
    std::env::set_var("ANALYZE_CACHE", base.join("cache"));
    std::env::set_var("ANALYZE_SHARED_CACHE", "off");
    std::env::set_var("WALK_CACHE", "off");

    let (first, outcome) = errors(&root);
    assert!(outcome.starts_with("full"), "the first model is a full parse: {outcome}");
    assert!(in_a(&first) > 0, "the broken file's error is in the base: {first:?}");

    std::fs::write(root.join("code/a.dm"), CLEAN).unwrap();
    let (fixed, outcome) = errors(&root);
    assert!(outcome.starts_with("reused"), "the fix is spliced, not a full parse: {outcome}");
    assert_eq!(in_a(&fixed), 0, "the fixed file's error is gone without clearing the cache: {fixed:?}");

    // Broken again, as a patch: the error comes back from the patch's own parse.
    std::fs::write(root.join("code/a.dm"), broken(CLEAN)).unwrap();
    let (again, outcome) = errors(&root);
    assert!(outcome.starts_with("reused"), "the edit is spliced: {outcome}");
    assert!(in_a(&again) > 0, "a patch's parse error is the model's: {again:?}");

    // Fixed again: the delta's patch for the broken content is replaced, its error with it.
    std::fs::write(root.join("code/a.dm"), CLEAN).unwrap();
    let (last, outcome) = errors(&root);
    assert!(outcome.starts_with("reused"), "the fix is spliced: {outcome}");
    assert_eq!(in_a(&last), 0, "fixed again, no error: {last:?}");
    let _ = std::fs::remove_dir_all(&base);
}
