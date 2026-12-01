//! A whole-tree generator that names its inputs (`Generator::fold_inputs`) keeps its rendered output under their digest
//! (`incr::fold`): an edit that changes none of them (a proc body) renders nothing, and an edit that changes one (a marker, a var's
//! declared type the model answers) renders afresh, byte for byte what a cold run with fresh caches renders.

mod common;

use std::path::{Path, PathBuf};

const SOURCE: &str = "/obj/thing
/obj/thing/proc/f()
\treturn 1
CAPABILITIES(/obj/thing)
\tref_one(nameof(partner))
";

fn declare(tree: &Path) -> String {
    std::fs::read_to_string(tree.join("code/engine/_generated/declare.dm")).unwrap().replace("\r\n", "\n")
}

/// Runs gen on `tree` with the cache `cache`: declare.dm and whether its fold rendered (in any of the run's passes).
fn gen(tree: &Path, cache: &Path) -> (String, bool) {
    std::env::set_var("DQ_ANALYZE_CACHE", cache);
    let before = dq_analyze::incr::fold_renders("declare");
    let _ = dq_analyze::sem::cli::gen(&[], tree);
    (declare(tree), dq_analyze::incr::fold_renders("declare") > before)
}

#[test]
fn a_fold_renders_only_when_an_input_changed_and_then_as_a_cold_run_does() {
    common::production_parse();
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let repo = manifest.parent().unwrap().parent().unwrap();
    let base = std::env::temp_dir().join(format!("dq-gen-fold-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let tree = base.join("tree");
    std::fs::create_dir_all(tree.join("code")).unwrap();
    std::fs::create_dir_all(tree.join("tools/ci")).unwrap();
    std::fs::copy(repo.join("tools/ci/lint_scopes.toml"), tree.join("tools/ci/lint_scopes.toml")).unwrap();
    std::fs::write(tree.join("code/a.dm"), SOURCE).unwrap();
    // The var's declaration sits in a file that declares nothing else: an edit of its type changes no fold input, only a lookup.
    std::fs::write(tree.join("code/b.dm"), "/obj/thing/var/obj/partner\n").unwrap();
    std::env::set_var("DQ_GEN_STORE", "off");
    std::env::set_var("DQ_ANALYZE_SHARED_CACHE", "off");
    let warm = base.join("warm");

    let (first, rendered) = gen(&tree, &warm);
    assert_eq!(rendered, true, "the first run renders");
    assert!(first.contains("\"/obj/thing|partner\"] = /obj"), "the relation's var type comes from the model:\n{first}");

    // A body edit: no input changed, nothing is rendered, the file is as it was.
    std::fs::write(tree.join("code/a.dm"), SOURCE.replace("return 1", "return 2")).unwrap();
    let (body, rendered) = gen(&tree, &warm);
    assert_eq!(rendered, false, "a body edit must not render declare");
    assert_eq!(body, first);

    // Edits that change what declare reads: the model's answer (the var's declared type, in b.dm), a marker (a second relation, in a.dm).
    let edits: [(&str, &str, fn(&str) -> String, &str); 2] = [
        ("a var type", "code/b.dm", |s| s.replace("var/obj/partner", "var/obj/item/partner"), "\"/obj/thing|partner\"] = /obj/item"),
        ("a marker", "code/a.dm", |s| format!("{s}\tref_one(nameof(other))\n/obj/thing/var/obj/machinery/other\n"), "\"/obj/thing|other\"] = /obj/machinery"),
    ];
    for (n, (what, file, edit, want)) in edits.into_iter().enumerate() {
        let text = edit(&std::fs::read_to_string(tree.join(file)).unwrap());
        std::fs::write(tree.join(file), &text).unwrap();
        let (warm_text, rendered) = gen(&tree, &warm);
        assert_eq!(rendered, true, "{what}: renders");
        assert!(warm_text.contains(want), "{what}: {want} missing:\n{warm_text}");
        // Cold: no store at all (in this process the stores are shared by every cache directory, as in the daemon).
        dq_analyze::incr::suspend(true);
        let (cold_text, rendered) = gen(&tree, &base.join(format!("cold{n}")));
        dq_analyze::incr::suspend(false);
        assert_eq!(rendered, true, "{what}: a run without stores renders");
        assert_eq!(warm_text, cold_text, "{what}: the warm run differs from a cold one");
    }
    let _ = std::fs::remove_dir_all(&base);
}
