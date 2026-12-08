//! Proof 1 of `runtime/docs/aot.md` on the interpreter corpus (`runtime/conformance/snippets`, the in-memory host): the corpus
//! run with every generated body installed must print exactly what the interpreter prints. `AOT_CORPUS_DMB` names the corpus
//! `.dmb` the bodies were generated from (`runtime/tools/aot_corpus_proof.sh` builds it, generates and runs this); without it
//! the test says so and passes.

use rustydream_bvm::aot::Select;
use rustydream_bvm::conformance as c;

#[test]
fn corpus_generated_matches_interpreted() {
    let Some(dmb) = std::env::var_os("AOT_CORPUS_DMB") else {
        eprintln!("AOT_CORPUS_DMB not set: run runtime/tools/aot_corpus_proof.sh");
        return;
    };
    let dmb = std::path::PathBuf::from(dmb);
    assert!(rustydream_game_aot::GENERATED, "game-aot was built with no generated bodies");
    let off = c::run_bvm(&dmb).unwrap_or_else(|e| panic!("interpreted: {e}"));
    let mut report = None;
    let mut entered = 0;
    let entries = rustydream_game_aot::entries::<c::MemHost>();
    let on = c::run_bvm_with(
        &dmb,
        |vm| {
            report = Some(vm.install_aot(&entries, &Select::All));
        },
        |vm| entered = vm.aot_entered(),
    );
    let on = on.unwrap_or_else(|e| panic!("generated: {e}"));
    let report = report.expect("installed");
    eprintln!("{} ; {entered} frames entered a generated body", report.summary());
    assert!(entered > 0, "no frame ran a generated body");
    assert!(report.installed > 0, "no proc of the corpus has a generated body: generated from another corpus build?");
    assert!(report.stale.is_empty(), "stale bodies: {:?}", report.stale);
    let mut first = None;
    for (i, (a, b)) in off.iter().zip(on.iter()).enumerate() {
        if a != b {
            first = Some((i, a.clone(), b.clone()));
            break;
        }
    }
    assert!(first.is_none() && off.len() == on.len(), "generated differs from interpreted (lines {} vs {}), first difference: {first:?}", off.len(), on.len());
    eprintln!("corpus: {} lines identical with {} procs generated", off.len(), report.installed);
}
