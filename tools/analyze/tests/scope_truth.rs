//! A model-reading lint's sites do not depend on which lints run beside it or on which caches are warm. `typed_stores` reads the semantic
//! model, which parses `fluffstation.dme`, and the `.dme` includes `.dm` files under `maps/` that the lint's own selection (`code/**/*.dm`)
//! does not name. The engine used to load only the chosen lints' selections, so a `--lint typed_stores` run dropped the maps/ sites
//! (the site's line text comes from the tree) while a full run, whose other lints load maps/, kept them; and the tree result was keyed on
//! the lint's own files only, so a warm `--lint typed_stores` run replayed the full run's answer while a cold one did not.
//!
//! Compared: an uncached run of the lint alone, a cached run beside a lint that selects maps/, then the lint alone on that warm cache, then
//! an edit of the maps/ file (the warm cache must not serve the old answer).

mod common;

use analyze_core::run::{Engine, Options};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const CODE: &str = "/obj/thing
\tvar/list/items = list()
/obj/thing/proc/fill()
\titems = 5
";

const MAPS: &str = "/obj/thing/proc/map_fill()
\titems = 7
";

fn make_tree(base: &Path, repo: &Path) -> PathBuf {
    let tree = base.join("tree");
    std::fs::create_dir_all(tree.join("code")).unwrap();
    std::fs::create_dir_all(tree.join("maps/common")).unwrap();
    std::fs::write(tree.join("code/a.dm"), CODE).unwrap();
    std::fs::write(tree.join("maps/common/m.dm"), MAPS).unwrap();
    std::fs::write(tree.join("fluffstation.dme"), "#include \"code/a.dm\"\n#include \"maps/common/m.dm\"\n").unwrap();
    std::fs::create_dir_all(tree.join("tools/ci")).unwrap();
    std::fs::copy(repo.join("tools/ci/lint_scopes.toml"), tree.join("tools/ci/lint_scopes.toml")).unwrap();
    tree
}

fn sites(tree: &Path, lints: &[&str], no_cache: bool) -> BTreeSet<(String, String, u32)> {
    let opts = Options { root: tree.to_path_buf(), lints: lints.iter().map(|s| s.to_string()).collect(), no_cache, raw: true, ..Default::default() };
    let engine = Engine::new(analyze_core::run::registry(), opts).expect("engine");
    let lint = engine.reg.find("typed_stores").expect("typed_stores lint");
    let (run, _, _) = engine.scan(lint);
    run.sites.iter().map(|s| (s.rule.clone(), s.rel.clone(), s.line)).collect()
}

#[test]
fn model_lint_sites_do_not_depend_on_the_other_lints_or_the_caches() {
    common::production_parse();
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let repo = manifest.parent().unwrap().parent().unwrap();
    let base = std::env::temp_dir().join(format!("fluff-scope-truth-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::env::set_var("ANALYZE_SHARED_CACHE", "off");
    std::env::set_var("GEN_STORE", "off");
    std::env::set_var("ANALYZE_CACHE", base.join("cache"));
    let tree = make_tree(&base, repo);

    let cold = sites(&tree, &["typed_stores"], true);
    assert!(cold.iter().any(|s| s.1 == "code/a.dm"), "the fixture must make a site in code/: {cold:?}");
    assert!(cold.iter().any(|s| s.1 == "maps/common/m.dm"), "a cold run of the lint alone must report the .dme's maps/ site: {cold:?}");

    let beside = sites(&tree, &["typed_stores", "allow_annotations"], false);
    assert_eq!(beside, cold, "a run beside a lint that selects maps/ differs from the lint alone");
    let warm = sites(&tree, &["typed_stores"], false);
    assert_eq!(warm, cold, "the lint alone on a warm cache differs from a cold run");

    // An edit only under maps/ must reach a warm run.
    std::fs::write(tree.join("maps/common/m.dm"), "/obj/thing/proc/map_fill()\n\titems = list()\n").unwrap();
    let edited_warm = sites(&tree, &["typed_stores"], false);
    let edited_cold = sites(&tree, &["typed_stores"], true);
    assert_eq!(edited_warm, edited_cold, "a warm run served a result from before the maps/ edit");
    assert!(!edited_cold.iter().any(|s| s.1 == "maps/common/m.dm"), "the fixed maps/ store must no longer be a site: {edited_cold:?}");
    let _ = std::fs::remove_dir_all(&base);
}
