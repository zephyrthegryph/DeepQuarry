//! `ProjectionOutput::class_set` over procedure changes (piece 10 of incremental_core.md section 23): an owner whose
//! chains, declarations or membership differ joins the set; a declaration whose mode alone differs is a row to write.
use super::*;

fn proc_key(owner: &str, name: &str) -> Key {
    Key::Proc { owner: SymbolId::of(owner), name: SymbolId::of(name), occurrence: 0 }
}
fn chain(owner: &str, name: &str) -> ProcedureChain {
    ProcedureChain {
        owner: SymbolId::of(owner),
        name: SymbolId::of(name),
        verb: false,
        entries: Arc::from(vec![proc_key(owner, name)]),
    }
}
/// A projection output with `procs` (owner, name, declared mode) and nothing else.
fn output(procs: &[(&str, &str, bool)]) -> ProjectionOutput {
    ProjectionOutput {
        source_features: Default::default(),
        procedure_declarations: Arc::new(procs.iter().map(|&(owner, name, mode)| (proc_key(owner, name), mode)).collect()),
        procedure_statics: Arc::from(Vec::new()),
        runtime_writes: Arc::from(Vec::new()),
        types: Arc::from(
            ["/datum", "/datum/a", "/datum/b", "/datum/a/c"]
                .iter()
                .map(|path| TypeProjection {
                    path: SymbolId::of(path),
                    parent: path.rsplit_once('/').map(|(parent, _)| SymbolId::of(if parent.is_empty() { "/" } else { parent })),
                })
                .collect::<Vec<_>>(),
        ),
        fields: Arc::from(Vec::new()),
        chains: Arc::from(procs.iter().map(|&(owner, name, _)| chain(owner, name)).collect::<Vec<_>>()),
        procedure_membership: Arc::from(procs.iter().map(|&(owner, name, _)| proc_key(owner, name)).collect::<Vec<_>>()),
    }
}
fn classes(paths: &[&str]) -> std::collections::BTreeSet<SymbolId> {
    paths.iter().map(|path| SymbolId::of(path)).collect()
}

/// A procedure removed from a class: its class joins the set by its chains, declarations and membership (one class,
/// counted once, by its chains), and no other class does.
#[test]
fn a_removed_procedure_brings_its_class_into_the_set() {
    let symbols = dm_ir::SymbolTable::default();
    let before = output(&[("/datum/a", "p1", true), ("/datum/a", "p2", true), ("/datum/b", "q", true)]);
    let after = output(&[("/datum/a", "p1", true), ("/datum/b", "q", true)]);
    let set = before.class_set(&after, &symbols).unwrap();
    assert_eq!(set.classes, classes(&["/datum/a"]));
    assert!(set.modes.is_empty());
    assert_eq!(set.joined, [1, 0, 0]);
}

/// A procedure added to a class with no other change (its chain is new): the class joins the set; a class outside it
/// with an unchanged chain does not. The descendant `/datum/a/c` does not join: chains are per owner, a descendant's
/// procedure list holds its own procedures.
#[test]
fn an_added_chain_outside_the_set_brings_its_class_into_the_set() {
    let symbols = dm_ir::SymbolTable::default();
    let before = output(&[("/datum/a", "p1", true), ("/datum/b", "q", true)]);
    let after = output(&[("/datum/a", "p1", true), ("/datum/a", "p3", true), ("/datum/b", "q", true)]);
    let set = before.class_set(&after, &symbols).unwrap();
    assert_eq!(set.classes, classes(&["/datum/a"]));
    assert!(set.modes.is_empty());
    // Membership alone (the same chains and declarations, another order within the owner) joins the owner too.
    let reordered = output(&[("/datum/a", "p3", true), ("/datum/a", "p1", true), ("/datum/b", "q", true)]);
    let mut moved = after.clone();
    moved.procedure_membership = Arc::clone(&reordered.procedure_membership);
    let set = after.class_set(&moved, &symbols).unwrap();
    assert_eq!(set.classes, classes(&["/datum/a"]));
    assert_eq!(set.joined, [0, 0, 1]);
}

/// A declaration whose mode alone changed (a `proc` declared anew becomes an override, or back): no class joins; the
/// procedure's row is written again.
#[test]
fn a_mode_change_writes_the_row_and_joins_no_class() {
    let symbols = dm_ir::SymbolTable::default();
    let before = output(&[("/datum/a", "p1", true), ("/datum/b", "q", true)]);
    let after = output(&[("/datum/a", "p1", false), ("/datum/b", "q", true)]);
    let set = before.class_set(&after, &symbols).unwrap();
    assert!(set.classes.is_empty());
    assert_eq!(set.modes, vec![proc_key("/datum/a", "p1")]);
}

/// A removed key that is not per class still composes in full: here the procedure statics.
#[test]
fn a_part_that_is_not_per_class_still_refuses() {
    let symbols = dm_ir::SymbolTable::default();
    let before = output(&[("/datum/a", "p1", true)]);
    let mut after = before.clone();
    after.runtime_writes = Arc::from(vec![(0usize, dm_link::InitializerIdentity::Global)]);
    assert_eq!(before.class_set(&after, &symbols), Err("runtime writes".to_string()));
}
