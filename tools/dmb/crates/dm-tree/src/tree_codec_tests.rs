//! Stored front-end trees: the round trip, admission by the retained comparison, and every change that must decline it.
use super::*;
use crate::frontend::{build_with_executor_and_semantic_state, ColdFrontend, FrontendConfig, RetainedSemanticTree, StoredTrees};
use std::path::Path;
use std::sync::Mutex;

struct Source(String);
impl dm_preprocess::SourceProvider for Source {
    fn read(&self, _: &Path) -> Result<String, String> {
        Ok(self.0.clone())
    }
}
/// Records in memory, newest first; encodes run at once.
#[derive(Default)]
struct Memory {
    records: Mutex<Vec<(u128, u128, Vec<u8>)>>,
}
impl StoredTrees for Memory {
    fn load(&self, key: u128, admit: &mut dyn FnMut(&[u8]) -> bool) {
        let records = self.records.lock().unwrap().clone();
        for (_, _, bytes) in records.iter().rev().filter(|(stored, _, _)| *stored == key) {
            if admit(bytes) {
                return;
            }
        }
    }
    fn load_by_identity(&self, identity: u128, admit: &mut dyn FnMut(&[u8]) -> bool) {
        let records = self.records.lock().unwrap().clone();
        for (_, _, bytes) in records.iter().rev().filter(|(_, stored, _)| *stored == identity) {
            if admit(bytes) {
                return;
            }
        }
    }
    fn store(&self, key: u128, identity: u128, encode: Box<dyn FnOnce() -> Option<Vec<u8>> + Send>) {
        if let Some(bytes) = encode() {
            self.records.lock().unwrap().push((key, identity, bytes));
        }
    }
}
impl Memory {
    fn count(&self) -> usize {
        self.records.lock().unwrap().len()
    }
}
const SOURCE: &str = "\
#define LIMIT 4
/datum/thing
\tvar/count = 1
\tvar/list/items = list(\"a\" = 1, 2)
\tvar/const/MAX = LIMIT * 2
\tvar/tmp/name = \"thing\"
\tvar/matrix[3]
/datum/thing/proc/act(mob/user as mob in view(), amount = 2, ...)
\tset name = \"Act\"
\tset category = \"Things\"
\treturn amount + MAX
/datum/thing/child
\tcount = 3
/datum/thing/child/act(mob/user, amount)
\t. = ..()
\treturn 7
/proc/global_helper(a, b = \"x\")
\treturn a
/var/global_value = 12
";
fn build(state: Option<&mut RetainedSemanticTree>, source: &str) -> ColdFrontend {
    let executor = dm_exec::BuildExecutor::new(1).unwrap();
    build_with_executor_and_semantic_state(
        Path::new("project.dme"),
        &Source(source.into()),
        &Default::default(),
        FrontendConfig { workers: 1, engine: None, observer: None },
        None,
        &executor,
        state,
    )
    .unwrap_or_else(|diagnostics| panic!("{diagnostics:?}"))
}
fn executor() -> dm_exec::BuildExecutor {
    dm_exec::BuildExecutor::new(2).unwrap()
}
fn with_store(store: &Arc<Memory>) -> RetainedSemanticTree {
    let mut state = RetainedSemanticTree::new();
    state.attach_store(Some(Arc::clone(store) as Arc<dyn StoredTrees>));
    state
}
struct Parts {
    tree: Arc<SemanticTree>,
    leaves: SkeletonRoster,
    symbols: Arc<SymbolTable>,
    engine: Option<EngineSeed>,
}
trait EntryParts {
    fn entry_for_tests(&self) -> Parts;
}
impl EntryParts for RetainedSemanticTree {
    fn entry_for_tests(&self) -> Parts {
        let (tree, leaves, symbols, engine) = self.entry_parts_for_tests();
        Parts { tree, leaves, symbols, engine }
    }
}
fn fresh(source: &str) -> ColdFrontend {
    build(Some(&mut RetainedSemanticTree::new()), source)
}

#[test]
fn a_stored_tree_round_trips_exactly() {
    let store = Arc::new(Memory::default());
    let mut state = with_store(&store);
    let built = build(Some(&mut state), SOURCE);
    assert_eq!(store.count(), 1, "a tree built without a predecessor is stored");
    let entry = state.entry_for_tests();
    let bytes = encode(&entry.tree, &entry.leaves, &entry.symbols, entry.engine.as_ref()).unwrap();
    assert_eq!(bytes, store.records.lock().unwrap()[0].2, "encoding is deterministic");
    let restored = decode(&bytes, &entry.leaves, &executor()).unwrap().expect("the same leaves admit");
    assert_eq!(first_difference(&restored.tree, &built.snapshot.tree), None);
    assert_eq!(restored.symbols.ordered(), entry.symbols.ordered());
    // Re-encoding the decoded tree gives the same bytes.
    assert_eq!(encode(&restored.tree, &entry.leaves, &restored.symbols, restored.engine.as_ref()).unwrap(), bytes);
    // The restored tree's metadata is the current leaves' own owners where a leaf holds it.
    let leaf_owners: std::collections::HashSet<_> = entry
        .leaves
        .iter()
        .filter_map(|row| match row {
            Skeleton::Member { metadata, .. } => Some(Arc::as_ptr(metadata)),
            Skeleton::Type { .. } => None,
        })
        .collect();
    let shared_built = built.snapshot.tree.members.iter().filter(|m| leaf_owners.contains(&Arc::as_ptr(&m.metadata))).count();
    let shared_restored = restored.tree.members.iter().filter(|m| leaf_owners.contains(&Arc::as_ptr(&m.metadata))).count();
    assert!(shared_built > 0);
    assert_eq!(shared_restored, shared_built, "a restored tree shares metadata with the leaves as a built one does");
    // Every truncation is an error, never a panic or another tree.
    let pool = executor();
    for length in (0..bytes.len()).step_by(7) {
        assert!(decode(&bytes[..length], &entry.leaves, &pool).is_err(), "a record cut at {length} bytes decoded");
    }
    // Other leaves: declined, not an error.
    let other = with_store(&Arc::new(Memory::default()));
    let mut other = other;
    build(Some(&mut other), &SOURCE.replace("count = 3", "count = 4"));
    assert!(decode(&bytes, &other.entry_for_tests().leaves, &executor()).unwrap().is_none());
}

#[test]
fn a_new_state_restores_the_stored_tree_and_every_declaration_change_declines_it() {
    let store = Arc::new(Memory::default());
    build(Some(&mut with_store(&store)), SOURCE);
    // A new process: the stored tree is admitted, equal to a built one, and nothing new is stored.
    let mut state = with_store(&store);
    let restored = build(Some(&mut state), SOURCE);
    assert_eq!(state.restored(), 1);
    assert_eq!(state.rebuilds(), 0);
    assert_eq!(first_difference(&restored.snapshot.tree, &fresh(SOURCE).snapshot.tree), None);
    assert_eq!(store.count(), 1);
    // A body edit leaves the rows alone: restored.
    let body = SOURCE.replace("return 7", "return 8");
    let mut state = with_store(&store);
    let edited = build(Some(&mut state), &body);
    assert_eq!(state.restored(), 1);
    assert_eq!(first_difference(&edited.snapshot.tree, &fresh(&body).snapshot.tree), None);
    // Each declaration change: another key (no stored tree), built and stored.
    for (index, changed) in [
        SOURCE.replace("count = 3", "count = 5"),
        SOURCE.replace("var/tmp/name", "var/name"),
        SOURCE.replace("amount = 2, ...", "amount = 3, ..."),
        SOURCE.replace("set name = \"Act\"", "set name = \"Do\""),
        SOURCE.replace("#define LIMIT 4", "#define LIMIT 5"),
        format!("{SOURCE}/datum/thing/var/added = 1\n"),
    ]
    .iter()
    .enumerate()
    {
        let before = store.count();
        let mut state = with_store(&store);
        let built = build(Some(&mut state), changed);
        assert_eq!(state.restored(), 0, "change {index} restored the stored tree");
        assert_eq!(state.rebuilds(), 1);
        assert_eq!(store.count(), before + 1, "change {index} stored no tree");
        assert_eq!(first_difference(&built.snapshot.tree, &fresh(changed).snapshot.tree), None);
    }
}

#[test]
fn a_stored_tree_under_a_colliding_key_or_unreadable_is_declined() {
    let store = Arc::new(Memory::default());
    build(Some(&mut with_store(&store)), SOURCE);
    let changed = SOURCE.replace("count = 3", "count = 6");
    let mut probe = with_store(&Arc::new(Memory::default()));
    build(Some(&mut probe), &changed);
    let changed_key = key(&probe.entry_for_tests().leaves, None);
    let stored = store.records.lock().unwrap()[0].2.clone();
    // Another tree's bytes under this request's key (a colliding hint): the rows differ, so it is declined.
    let colliding = Arc::new(Memory::default());
    colliding.records.lock().unwrap().push((changed_key, 0, stored.clone()));
    let mut state = with_store(&colliding);
    let built = build(Some(&mut state), &changed);
    assert_eq!(state.restored(), 0);
    assert_eq!(first_difference(&built.snapshot.tree, &fresh(&changed).snapshot.tree), None);
    // Corrupt bytes under the right key: declined, built.
    let corrupt = Arc::new(Memory::default());
    let source_key = key(&with_built(SOURCE).entry_for_tests().leaves, None);
    let mut damaged = stored.clone();
    let middle = damaged.len() / 2;
    damaged.truncate(middle);
    corrupt.records.lock().unwrap().push((source_key, 0, damaged));
    let mut state = with_store(&corrupt);
    build(Some(&mut state), SOURCE);
    assert_eq!(state.restored(), 0);
    assert_eq!(state.rebuilds(), 1);
}
fn with_built(source: &str) -> RetainedSemanticTree {
    let mut state = RetainedSemanticTree::new();
    build(Some(&mut state), source);
    state
}

#[test]
fn other_symbols_or_another_engine_decline_a_stored_tree_with_the_same_rows() {
    let store = Arc::new(Memory::default());
    let executor = dm_exec::BuildExecutor::new(1).unwrap();
    let adapted = |extra: Option<&str>| {
        let mut symbols = dm_ir::SymbolTable::default();
        let path = symbols.intern("/datum/a").unwrap();
        if let Some(extra) = extra {
            symbols.intern(extra).unwrap();
        }
        crate::SharedAdaptedDeclarations {
            symbol_catalog: None,
            symbols,
            skeletons: crate::skeleton_roster::SkeletonRoster::from_owned(vec![Skeleton::Type { path, explicit_parent: None }]),
            origins: vec![crate::Provenance {
                span: dm_ir::Span::default(),
                include_occurrence: 0,
                region: 0,
                expansion_stack: Arc::from([]),
            }]
            .into(),
        }
    };
    let mut first = with_store(&store);
    first.resolve(adapted(None), None, |_, _, _| panic!("resolution failed"), &executor).unwrap();
    assert_eq!(store.count(), 1);
    let mut same = with_store(&store);
    same.resolve(adapted(None), None, |_, _, _| panic!("resolution failed"), &executor).unwrap();
    assert_eq!(same.restored(), 1);
    // The same rows with another spelling in the table: the stored entry's ordered symbols differ, so it is not admitted.
    let mut other = with_store(&store);
    let built = other.resolve(adapted(Some("other_spelling")), None, |_, _, _| panic!("resolution failed"), &executor).unwrap();
    assert_eq!(other.restored(), 0);
    assert!(built.tree.symbols().text(dm_ir::SymbolId::of("other_spelling")).is_some());
    // Another engine: another key.
    let engine = crate::frontend::EngineSeed {
        identity: 7,
        symbols: dm_ir::SymbolTable::default(),
        hierarchy: crate::EngineHierarchy { schema: 1, parents: vec![(dm_ir::SymbolId::of("/"), None)] },
        intrinsics: Arc::from([]),
        fields: Arc::from([]),
    };
    let rows = adapted(None).skeletons;
    assert_ne!(key(&rows, Some(&engine)), key(&rows, None));
    let other_engine = crate::frontend::EngineSeed { identity: 8, ..engine.clone() };
    assert_ne!(key(&rows, Some(&engine)), key(&rows, Some(&other_engine)));
}

#[test]
fn a_restored_entry_takes_the_update_path_on_the_next_declaration_edit() {
    let store = Arc::new(Memory::default());
    build(Some(&mut with_store(&store)), SOURCE);
    // A session that began from the stored tree, then edits a default and adds a member.
    let mut state = with_store(&store);
    build(Some(&mut state), SOURCE);
    assert_eq!(state.restored(), 1);
    for changed in [SOURCE.replace("count = 3", "count = 9"), format!("{}/datum/thing/var/extra = 2\n", SOURCE.replace("count = 3", "count = 9"))] {
        let next = build(Some(&mut state), &changed);
        assert_eq!(state.rebuilds(), 0, "the restored entry was dropped instead of updated");
        assert_eq!(
            crate::metadata_update::splice::first_difference(&next.snapshot.tree, &fresh(&changed).snapshot.tree),
            None
        );
    }
    assert!(state.metadata_updates() >= 2);
}

#[test]
fn a_hinted_predecessor_of_other_rows_is_restored_and_the_edit_is_computed_from_it() {
    let store = Arc::new(Memory::default());
    let mut first = with_store(&store);
    let base = build(Some(&mut first), SOURCE);
    let identity = base.snapshot.tree.identity();
    // The standalone decode rebuilds the stored leaves and the tree exactly.
    let entry = first.entry_for_tests();
    let bytes = store.records.lock().unwrap()[0].2.clone();
    let (restored, leaves) = decode_standalone(&bytes, &executor()).unwrap();
    assert!(leaves.same_rows(&entry.leaves), "the stored leaves are the built ones");
    assert_eq!(first_difference(&restored.tree, &base.snapshot.tree), None);
    for length in (0..bytes.len()).step_by(11) {
        assert!(decode_standalone(&bytes[..length], &executor()).is_err(), "a record cut at {length} bytes decoded");
    }
    // A new process builds another declaration set (an appended proc) with the first set's tree hinted: it restores that
    // tree as its predecessor, the appended callables are relative to it, and the tree equals a fresh build.
    let appended = format!("{SOURCE}/proc/appended_helper()\n\treturn 3\n");
    let mut state = with_store(&store);
    state.hint_predecessors(vec![0x1234, identity]);
    let next = build(Some(&mut state), &appended);
    assert_eq!(state.restored(), 0, "the request's own rows have no stored tree");
    assert_eq!(state.predecessors_restored(), 1);
    assert_eq!(state.rebuilds(), 0, "the edit was not derived from the predecessor");
    assert_eq!(
        next.snapshot.tree.appended_callables().map(|appended| appended.from_identity),
        Some(identity),
        "the appended callables are relative to the hinted tree"
    );
    assert_eq!(
        crate::metadata_update::splice::first_difference(&next.snapshot.tree, &fresh(&appended).snapshot.tree),
        None
    );
    assert_eq!(store.count(), 2, "a tree derived from a predecessor is stored too");
    // A new process of the derived rows restores the derived tree: no rebuild, nothing stored again, equal to a fresh build by
    // declaration position (a derived tree keeps the slots its session gave it).
    let mut state = with_store(&store);
    state.hint_predecessors(vec![0x1234]);
    let restored = build(Some(&mut state), &appended);
    assert_eq!(state.restored(), 1);
    assert_eq!(state.rebuilds(), 0);
    assert_eq!(
        crate::metadata_update::splice::first_difference(&restored.snapshot.tree, &fresh(&appended).snapshot.tree),
        None
    );
    assert_eq!(store.count(), 2);
    // A hint of an identity nothing stored and rows nothing stored: built as in a new process, and stored.
    let other = format!("{appended}/proc/other_helper()\n\treturn 5\n");
    let mut state = with_store(&store);
    state.hint_predecessors(vec![0x1234]);
    let built = build(Some(&mut state), &other);
    assert_eq!(state.predecessors_restored(), 0);
    assert_eq!(state.rebuilds(), 1);
    assert_eq!(first_difference(&built.snapshot.tree, &fresh(&other).snapshot.tree), None);
    assert_eq!(store.count(), 3);
}

/// A session's declaration edits (update, splice and rebuild paths, each derived from the tree before it) store every new
/// declaration set once, and a new process hinted with the newest one restores it as its predecessor: the chain a test
/// server follows across restarts, each a new session after an eviction, never falls back to an older tree.
#[test]
fn every_declaration_set_a_session_derives_is_stored_once_and_is_the_next_processs_predecessor() {
    let store = Arc::new(Memory::default());
    let mut session = with_store(&store);
    build(Some(&mut session), SOURCE);
    assert_eq!(store.count(), 1);
    let edits = [
        SOURCE.replace("count = 3", "count = 9"),
        format!("{}/datum/thing/var/extra = 2\n", SOURCE.replace("count = 3", "count = 9")),
        format!("{}/datum/thing/var/extra = 2\n/datum/added\n\tvar/k = 1\n", SOURCE.replace("count = 3", "count = 9")),
    ];
    let mut identities = Vec::new();
    for (index, edit) in edits.iter().enumerate() {
        let next = build(Some(&mut session), edit);
        identities.push(next.snapshot.tree.identity());
        assert_eq!(store.count(), index + 2, "edit {index}: the derived declaration set was not stored");
    }
    assert!(session.metadata_updates() + session.rebuilds() >= 3);
    // A body edit and a revert to a stored set store nothing again.
    build(Some(&mut session), &edits[2].replace("return 7", "return 8"));
    build(Some(&mut session), &edits[1]);
    assert_eq!(store.count(), 4, "a declaration set already stored was stored again");
    // A new process with one more proc, hinted with the newest set: that tree is its predecessor and the append is relative to it.
    let newest = *identities.last().unwrap();
    let appended = format!("{}/proc/appended_helper()\n\treturn 3\n", edits[2]);
    let mut state = with_store(&store);
    state.hint_predecessors(vec![newest, identities[0]]);
    let next = build(Some(&mut state), &appended);
    assert_eq!(state.predecessors_restored(), 1);
    assert_eq!(state.rebuilds(), 0, "the edit was not derived from the newest stored set");
    assert_eq!(next.snapshot.tree.appended_callables().map(|appended| appended.from_identity), Some(newest));
    assert_eq!(
        crate::metadata_update::splice::first_difference(&next.snapshot.tree, &fresh(&appended).snapshot.tree),
        None
    );
}

/// A stable splice that removes a member frees its slot: the arena holds one
/// slot more than the order array. Such a tree is stored and restored exactly.
#[test]
fn a_tree_with_a_freed_slot_round_trips_exactly() {
    let mut source = String::from("/datum/many\n");
    for index in 0..40 {
        source.push_str(&format!("\tvar/v{index} = {index}\n"));
    }
    source.push_str("/datum/many/proc/total()\n\treturn v1 + v2\n");
    let mut state = with_store(&Arc::new(Memory::default()));
    build(Some(&mut state), &source);
    let edited = source.replace("\tvar/v7 = 7\n", "");
    let spliced = build(Some(&mut state), &edited);
    let entry = state.entry_for_tests();
    assert_eq!(entry.tree.members.len(), entry.tree.member_count() + 1, "the removed member's slot is freed");
    let bytes = encode(&entry.tree, &entry.leaves, &entry.symbols, entry.engine.as_ref()).unwrap();
    let restored = decode(&bytes, &entry.leaves, &executor()).unwrap().expect("the same leaves admit");
    // Slot for slot (the freed one included) and order for order; re-encoding gives the same bytes.
    assert_eq!(restored.tree.members.len(), entry.tree.members.len());
    assert!(restored.tree.members.iter().eq(entry.tree.members.iter()));
    assert!(restored.tree.member_order().iter().eq(entry.tree.member_order().iter()));
    assert_eq!(encode(&restored.tree, &entry.leaves, &restored.symbols, restored.engine.as_ref()).unwrap(), bytes);
    assert_eq!(crate::metadata_update::splice::first_difference(&restored.tree, &spliced.snapshot.tree), None);
    // By declaration position it is the tree a fresh build makes.
    assert_eq!(crate::metadata_update::splice::first_difference(&restored.tree, &fresh(&edited).snapshot.tree), None);
}

#[test]
fn sibling_hosts_share_only_equal_graphs_and_release_them_on_clear() {
    let owner = Arc::new(crate::SharedNormalizedDeclarations::default());
    let session = || {
        let mut state = RetainedSemanticTree::with_shared_normalized(Arc::clone(&owner));
        // Distinct empty stores rule out a disk hit.
        state.attach_store(Some(Arc::new(Memory::default())));
        state
    };
    let mut a = session();
    let initial = build(Some(&mut a), SOURCE);
    let mut b = session();
    let edited = build(Some(&mut b), &SOURCE.replace("return 7", "return 8"));
    assert!(Arc::ptr_eq(&initial.snapshot.tree, &edited.snapshot.tree));
    assert!(!Arc::ptr_eq(&initial.snapshot.occurrences, &edited.snapshot.occurrences));
    let mut c = session();
    let changed = SOURCE.replace("count = 3", "count = 4");
    let other = build(Some(&mut c), &changed);
    assert!(!Arc::ptr_eq(&initial.snapshot.tree, &other.snapshot.tree));
    assert_eq!(first_difference(&other.snapshot.tree, &fresh(&changed).snapshot.tree), None);
    a.clear();
    b.clear();
    let next = build(Some(&mut session()), SOURCE);
    assert!(!Arc::ptr_eq(&initial.snapshot.tree, &next.snapshot.tree));
}

#[test]
fn graph_survives_source_host_eviction_only_for_the_handoff() {
    let owner = Arc::new(crate::SharedNormalizedDeclarations::default());
    let session = || RetainedSemanticTree::with_shared_normalized(Arc::clone(&owner));
    let mut first = session();
    let original = build(Some(&mut first), SOURCE);
    let lease = first.graph_handoff().unwrap();
    drop(first);
    let mut second = session();
    let edited = build(Some(&mut second), &SOURCE.replace("return 7", "return 9"));
    assert!(Arc::ptr_eq(&original.snapshot.tree, &edited.snapshot.tree));
    drop(lease);
    let third = build(Some(&mut session()), SOURCE);
    assert!(Arc::ptr_eq(&third.snapshot.tree, &edited.snapshot.tree));
    drop(second);
    let rebuilt = build(Some(&mut session()), SOURCE);
    assert!(!Arc::ptr_eq(&original.snapshot.tree, &rebuilt.snapshot.tree));
}
