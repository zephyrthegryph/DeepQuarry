//! Generic exact observations shared by authored and resolved semantic queries.
//! Ordering is canonical by query; absent answers are ordinary recorded values.
mod input_delta;
mod receipt;
mod receipt_admission;
mod receipt_pool;
pub use input_delta::{DependencyCoverage, InputDelta};
pub use receipt::{Receipt, ReceiptIter, ReceiptStorageView};
pub use receipt_admission::ReceiptAdmission;
/// Current answers held outside the admission (a session query database's answer table).
/// `Some(true)`: the current answer to `query` equals `recorded`; `Some(false)`: it differs;
/// `None`: unknown, the admission compares the host's answer itself.
pub trait AnswerOracle<Q, A>: Sync {
    fn unchanged(&self, query: &Q, recorded: &A) -> Option<bool>;
    /// Whether the leaf at `address` is clean: its reads were entered in the oracle's reader index (`note_leaf_reads`) and
    /// no answer among them changed since (a change reaches its readers through the index). A clean leaf holds without its
    /// reads being asked again; a leaf the index does not hold, or one a change reached, is proven read by read.
    fn leaf_clean(&self, _address: usize) -> bool {
        false
    }
    /// Enter the leaf at `address`, just proven against this oracle alone, in its reader index under each query it read;
    /// `keep` holds the leaf so its address is not reused while the entry lives.
    fn note_leaf_reads(&self, _address: usize, _keep: Box<dyn KeptLeaf>, _reads: &mut dyn Iterator<Item = &Q>) {}
    /// Whether a leaf found clean is to be proven again as well (a verify run), with `proven_leaf_differs` told when that
    /// proof fails.
    fn verify_leaf_proofs(&self) -> bool {
        false
    }
    fn proven_leaf_differs(&self, _address: usize) {}
}
/// A leaf an oracle's reader index holds: the index drops it once nothing else does.
pub trait KeptLeaf: Send + Sync {
    fn holders(&self) -> usize;
}
impl<T: ?Sized + Send + Sync> KeptLeaf for std::sync::Arc<T> {
    fn holders(&self) -> usize {
        std::sync::Arc::strong_count(self)
    }
}
pub use receipt_pool::ReceiptGroupPool;
use std::{
    collections::BTreeMap,
    sync::Mutex,
};
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Observation<Q, A, D> {
    pub domain: D,
    pub query: Q,
    pub answer: A,
}
struct State<Q, A, D> {
    reads: BTreeMap<Q, Vec<Observation<Q, A, D>>>,
}
pub struct ObservationLedger<Q, A, D> {
    state: Mutex<State<Q, A, D>>,
}
impl<Q, A, D> Default for ObservationLedger<Q, A, D> {
    fn default() -> Self {
        Self {
            state: Mutex::new(State {
                reads: BTreeMap::new(),
            }),
        }
    }
}
impl<Q: Ord + Clone, A: Eq + Clone, D: Ord + Clone> ObservationLedger<Q, A, D> {
    /// Host evaluation occurs outside this lock.
    pub fn record(&self, query: Q, answer: A, domain: D) {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        let answers = state.reads.entry(query.clone()).or_default();
        if !answers
            .iter()
            .any(|read| read.domain == domain && read.answer == answer)
        {
            answers.push(Observation {
                domain,
                query,
                answer,
            });
        }
    }
    /// Consume a finished ledger in the same query order as reads(), moving
    /// the recorded observations instead of cloning the answer payloads.
    pub fn into_reads(self) -> Vec<Observation<Q, A, D>> {
        let reads = self.state.into_inner().unwrap_or_else(|e| e.into_inner()).reads;
        let mut result = Vec::with_capacity(reads.len());
        for mut values in reads.into_values() {
            result.append(&mut values);
        }
        result
    }
    pub fn reads(&self) -> Vec<Observation<Q, A, D>> {
        self.state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .reads
            .values()
            .flatten()
            .cloned()
            .collect()
    }
}
/// Equality is explicit so adapters retain their original canonical semantics.
pub fn first_changed<'a, Q, A, D>(
    reads: &'a [Observation<Q, A, D>],
    resolve: impl FnMut(&Q) -> A,
    equivalent: impl FnMut(&A, &A) -> bool,
) -> Option<&'a Q> {
    first_changed_iter(reads.iter(), resolve, equivalent)
}
/// Replay the same exact admission rule over flat or shared canonical leaves.
pub fn first_changed_iter<'a, Q: 'a, A: 'a, D: 'a>(
    reads: impl IntoIterator<Item = &'a Observation<Q, A, D>>,
    mut resolve: impl FnMut(&Q) -> A,
    mut equivalent: impl FnMut(&A, &A) -> bool,
) -> Option<&'a Q> {
    reads
        .into_iter()
        .find(|read| !equivalent(&resolve(&read.query), &read.answer))
        .map(|read| &read.query)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn authored_store_uses_the_same_negative_replay_and_owner_lifetime() {
        struct Host(bool);
        impl ObservationHost<&'static str, Option<u32>, &'static str> for Host {
            fn answer(&self, _: &&'static str) -> Option<u32> {
                self.0.then_some(7)
            }
        }
        let store = crate::ObservedArtifactStore::<usize, &'static str, Option<u32>, &'static str>::current_revision();
        let key: std::sync::Arc<[u8]> = std::sync::Arc::from(b"owner".as_slice());
        store.insert_with(
            key.clone(),
            vec![Observation {
                domain: "authored",
                query: "absent",
                answer: None,
            }],
            32,
            || 9,
        );
        let admitted = store.lookup(&key, &Host(false)).unwrap();
        assert_eq!(*admitted, 9);
        assert_eq!(store.lookup_explained(&key, &Host(true)).1, Some("absent"));
        store.retain_current_keys(std::iter::empty::<&[u8]>());
        assert!(store.lookup(&key, &Host(false)).is_none());
        assert_eq!(*admitted, 9);
    }
    #[test]
    fn negative_and_changed_answers_share_exact_replay() {
        let ledger = ObservationLedger::default();
        ledger.record("name", None::<u32>, "source");
        ledger.record("name", None::<u32>, "source");
        assert_eq!(ledger.reads().len(), 1);
        assert_eq!(
            first_changed(&ledger.reads(), |_| Some(3), |a, b| a == b),
            Some(&"name")
        );
        assert!(first_changed(&ledger.reads(), |_| None, |a, b| a == b).is_none());
    }
    #[test]
    fn recorded_queries_are_ordered() {
        let ledger = ObservationLedger::default();
        ledger.record(2, 9, "source");
        ledger.record(1, 8, "source");
        ledger.record(3, 7, "source");
        assert_eq!(
            ledger
                .reads()
                .iter()
                .map(|read| read.query)
                .collect::<Vec<_>>(),
            vec![1, 2, 3]
        );
    }
}

/// Immutable current host for either authored or resolved observations.
pub trait ObservationHost<Q, A: Eq, D> {
    fn answer(&self, query: &Q) -> A;
    /// Opaque hosts conservatively require ordinary observed replay.
    fn observes_answers(&self) -> bool {
        true
    }
    fn equivalent(&self, current: &A, previous: &A) -> bool {
        current == previous
    }

    /// Optional complete transparent observer path. Opaque/custom hosts keep
    /// their existing ordinary answer callbacks by default.
    fn supports_admitted_observation(&self) -> bool {
        false
    }
    fn answer_for_admission(&self, query: &Q) -> A {
        self.answer(query)
    }
    fn observe_admitted(&self, _read: &Observation<Q, A, D>) {}
}
impl<R: dm_ir::Resolver>
    ObservationHost<dm_ir::ResolveQuery, dm_ir::ResolvedMeaning, dm_ir::ReadDomain> for R
{
    fn observes_answers(&self) -> bool {
        self.observes_reads()
    }
    fn answer(&self, query: &dm_ir::ResolveQuery) -> dm_ir::ResolvedMeaning {
        self.resolve(*query)
    }
    fn supports_admitted_observation(&self) -> bool {
        self.transparent_receipt_observer().is_some()
    }
    fn answer_for_admission(&self, query: &dm_ir::ResolveQuery) -> dm_ir::ResolvedMeaning {
        match self.transparent_receipt_observer() {
            Some(observer) => observer.provider().resolve(*query),
            None => self.resolve(*query),
        }
    }
    fn observe_admitted(&self, read: &crate::ResolverRead) {
        if let Some(observer) = self.transparent_receipt_observer() {
            observer.record_answer(read.query, &read.answer, read.domain);
        }
    }
    fn equivalent(
        &self,
        current: &dm_ir::ResolvedMeaning,
        previous: &dm_ir::ResolvedMeaning,
    ) -> bool {
        current == previous || current.canonical_bytes() == previous.canonical_bytes()
    }
}

#[cfg(test)]
#[path = "observations/equivalent_tests.rs"]
mod equivalent_tests;
