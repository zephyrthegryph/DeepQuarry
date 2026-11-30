//! Stored directive plans (`dm_preprocess::regions::encode_plan`) as the previous plan of a state that remembers no frontend.
use super::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The files, each also served prepared (as a request's prepared inputs are) unless `read_only` is set.
struct Files(BTreeMap<PathBuf, String>, bool);
impl dm_preprocess::SourceProvider for Files {
    fn read(&self, path: &Path) -> Result<String, String> {
        self.0.get(path).cloned().ok_or_else(|| format!("missing {path:?}"))
    }
    fn prepared_source(&self, path: &Path) -> Option<Arc<dm_preprocess::regions::prepared_source::PreparedSource>> {
        if self.1 {
            return None;
        }
        let text = self.0.get(path)?;
        Some(dm_preprocess::regions::prepared_source::shared_prepared(text.as_str().into()))
    }
}
/// Plans in memory, in the order they were stored, offered newest first; encodes run at once. Trees are not stored.
#[derive(Default)]
struct Memory {
    plans: Mutex<Vec<(u128, Vec<u8>)>>,
    /// Candidates admitted by `load_plan`.
    admitted: Mutex<usize>,
}
impl StoredTrees for Memory {
    fn load(&self, _: u128, _: &mut dyn FnMut(&[u8]) -> bool) {}
    fn load_by_identity(&self, _: u128, _: &mut dyn FnMut(&[u8]) -> bool) {}
    fn store(&self, _: u128, _: u128, _: Box<dyn FnOnce() -> Option<Vec<u8>> + Send>) {}
    fn load_plan(&self, key: u128, admit: &mut dyn FnMut(&[u8]) -> bool) {
        let plans = self.plans.lock().unwrap().clone();
        for (_, bytes) in plans.iter().rev().filter(|(stored, _)| *stored == key) {
            if admit(bytes) {
                *self.admitted.lock().unwrap() += 1;
                return;
            }
        }
    }
    fn store_plan(&self, key: u128, encode: Box<dyn FnOnce() -> Option<Vec<u8>> + Send>) {
        if let Some(bytes) = encode() {
            self.plans.lock().unwrap().push((key, bytes));
        }
    }
}
impl Memory {
    fn stored(&self) -> usize {
        self.plans.lock().unwrap().len()
    }
    fn admitted(&self) -> usize {
        *self.admitted.lock().unwrap()
    }
}
fn files(b_body: &str) -> Files {
    files_served(b_body, false)
}
fn files_served(b_body: &str, read_only: bool) -> Files {
    Files(
        BTreeMap::from([
        (PathBuf::from("project.dme"), "#define N 3\n#include \"a.dm\"\n#include \"b.dm\"\n#include \"c.dm\"\n".to_string()),
        (PathBuf::from("a.dm"), "/proc/a()\n\treturn N\n".to_string()),
        (PathBuf::from("b.dm"), format!("#define LOCAL 5\n/proc/b()\n\treturn {b_body}\n#undef LOCAL\n")),
        (PathBuf::from("c.dm"), "/datum/thing\n\tvar/v = N\n/datum/thing/proc/act()\n\treturn v\n".to_string()),
        ]),
        read_only,
    )
}
fn build(files: &Files, store: Option<&Arc<Memory>>) -> ColdFrontend {
    let mut state = RetainedSemanticTree::one_shot();
    state.attach_store(store.map(|store| Arc::clone(store) as Arc<dyn StoredTrees>));
    let executor = dm_exec::BuildExecutor::new(2).unwrap();
    build_with_executor_and_semantic_state(
        Path::new("project.dme"),
        files,
        &BTreeMap::new(),
        FrontendConfig { workers: 2, engine: None, observer: None },
        None,
        &executor,
        Some(&mut state),
    )
    .unwrap_or_else(|diagnostics| panic!("{diagnostics:?}"))
}
fn assert_same(with: &ColdFrontend, without: &ColdFrontend) {
    dm_preprocess::regions::plans_equal(&with.plan, &without.plan).unwrap();
    assert_eq!(with.expanded.text.as_str(), without.expanded.text.as_str());
    assert_eq!(crate::tree_codec::first_difference(&with.snapshot.tree, &without.snapshot.tree), None);
    assert_eq!(with.bodies.len(), without.bodies.len());
}

#[test]
fn a_new_state_plans_from_the_newest_stored_plan_and_stores_each_new_one_once() {
    let store = Arc::new(Memory::default());
    let first = build(&files("LOCAL"), Some(&store));
    assert_eq!((store.stored(), store.admitted()), (1, 0), "a plan made with no previous one is stored");
    assert_same(&first, &build(&files("LOCAL"), None));
    // A new state with the same inputs restores it, and does not store the same plan again.
    let again = build(&files("LOCAL"), Some(&store));
    assert_eq!((store.stored(), store.admitted()), (1, 1));
    assert_same(&again, &first);
    // A body edit: the restored plan is the previous plan, the edited file is planned again; the new plan is stored.
    let edited = build(&files("LOCAL + 1"), Some(&store));
    assert_eq!((store.stored(), store.admitted()), (2, 2));
    assert_same(&edited, &build(&files("LOCAL + 1"), None));
    // The next state restores the newest of the two (the edit's), which is the plan of its inputs: nothing new is stored.
    let next = build(&files("LOCAL + 1"), Some(&store));
    assert_eq!((store.stored(), store.admitted()), (2, 3));
    assert_same(&next, &edited);
    // Reverting restores the newest plan (the edit's) and plans the reverted file again; the plan equals the first one.
    let reverted = build(&files("LOCAL"), Some(&store));
    assert_eq!((store.stored(), store.admitted()), (3, 4));
    assert_same(&reverted, &first);
    // An unreadable newest record is passed over: the one before it is restored, and the plan is the same.
    let mut corrupt = store.plans.lock().unwrap()[0].1.clone();
    corrupt[8..16].copy_from_slice(&u64::MAX.to_le_bytes());
    corrupt.truncate(corrupt.len() / 2);
    let key = dm_preprocess::regions::stored_plan_key(Path::new("project.dme"), &BTreeMap::new());
    store.plans.lock().unwrap().push((key, corrupt));
    let after_corrupt = build(&files("LOCAL"), Some(&store));
    assert_eq!(store.admitted(), 5);
    assert_same(&after_corrupt, &first);
}

/// A provider that only reads (no prepared sources): every stored file counts as changed, the manifest among them, so the
/// ordered pass plans everything; the result is the plan without a store.
#[test]
fn a_provider_without_prepared_sources_plans_everything_again() {
    let store = Arc::new(Memory::default());
    let first = build(&files_served("LOCAL", true), Some(&store));
    let again = build(&files_served("LOCAL", true), Some(&store));
    assert_eq!(store.admitted(), 1);
    assert_same(&again, &first);
    assert_same(&build(&files_served("LOCAL + 2", true), Some(&store)), &build(&files_served("LOCAL + 2", true), None));
}
