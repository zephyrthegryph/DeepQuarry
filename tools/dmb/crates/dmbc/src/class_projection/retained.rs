//! Owner-local symbolic payloads; current encounter placement never enters storage.
use super::{
    member_contribution::{self, MemberContribution},
    *,
};
use crate::lowering_memo::RecordingResolver;
use dm_ir::{ResolveQuery, Resolver};
use std::sync::atomic::{AtomicU64, Ordering};

pub struct ClassProjections {
    pub(crate) types: super::type_roster::TypeRoster,
    values: Arc<dm_session::ArtifactStore<OwnerProjection>>,
    publication: Arc<dm_session::ArtifactPublication<ProjectionLeases>>,
    pub(super) attempt: Arc<dm_session::ArtifactAttempt<ProjectionLeases>>,
    pub hits: AtomicU64,
    pub recomputed: AtomicU64,
    pub declined: AtomicU64,
    /// The session's query database: owner receipts are proven by its answer table and record no domain versions.
    answers: Option<Arc<crate::query_db::QueryDb>>,
}
pub(super) type ProjectionAttempt = dm_session::ArtifactAttempt<ProjectionLeases>;
pub(super) struct ProjectionLeases {
    values: dm_session::ObservedArtifactLease<
        OwnerProjection,
        dm_ir::ResolveQuery,
        dm_ir::ResolvedMeaning,
        dm_ir::ReadDomain,
    >,
    pub(super) types: super::type_roster::TypeLease,
    methods: std::sync::Mutex<Option<Arc<super::method_roster::MethodRoster>>>,
}
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct MemberInput {
    pub kind: MemberKind,
    pub definition: dm_tree::DefinitionMode,
    pub name: SymbolId,
    pub metadata: Arc<dm_ir::DeclarationMeaning>,
    pub default: Option<DefaultValue>,
}
// Current inputs are borrowed until reuse is decided. In particular, unchanged
// list/string defaults are never copied just to compare against their owner.
struct CurrentMemberInput<'a> {
    member: &'a dm_tree::MemberNode,
    default: Option<&'a DefaultValue>,
}
impl CurrentMemberInput<'_> {
    fn matches(&self, previous: &MemberInput) -> bool {
        previous.kind == self.member.kind
            && previous.definition == self.member.definition
            && previous.name == self.member.name
            && (Arc::ptr_eq(&previous.metadata, &self.member.metadata)
                || previous.metadata == self.member.metadata)
            && previous.default.as_ref() == self.default
    }
    fn into_owned(self) -> MemberInput {
        MemberInput {
            kind: self.member.kind,
            definition: self.member.definition,
            name: self.member.name,
            metadata: Arc::clone(&self.member.metadata),
            default: self.default.cloned(),
        }
    }
}
pub(crate) struct OwnerProjection {
    pub inputs: Vec<MemberInput>,
    pub values: Vec<MemberContribution>,
}
impl Default for ClassProjections {
    fn default() -> Self {
        let types = super::type_roster::TypeRoster::default();
        let values = crate::shared_store::artifact_core("class_projection.owners", None);
        let publication = Arc::new(dm_session::ArtifactPublication::default());
        let attempt = Arc::new(publication.begin(ProjectionLeases {
            values: values.lease(),
            types: types.lease(),
            methods: Default::default(),
        }));
        Self {
            types: types.for_attempt(Arc::clone(&attempt)),
            values,
            publication,
            attempt,
            hits: AtomicU64::new(0),
            recomputed: AtomicU64::new(0),
            declined: AtomicU64::new(0),
            answers: None,
        }
    }
}
struct Owner<'a> {
    /// The owner's type path.
    path: SymbolId,
    key: Vec<u8>,
    hit: Option<Arc<OwnerProjection>>,
    inputs: Vec<MemberInput>,
    produced: Vec<MemberContribution>,
    rejected_local_input: bool,
    recorder: RecordingResolver<'a, dm_tree::SemanticTree>,
    next: usize,
    /// This owner's members in source order with the default `produce` is given, for [`Request::prefetch`].
    pending: Vec<(dm_tree::MemberId, Option<&'a DefaultValue>)>,
    /// Contributions computed ahead by [`Request::prefetch`], consumed in order by `produce`.
    prefetched: std::collections::VecDeque<Result<MemberContribution, ProjectionError>>,
}
pub(super) struct Request<'a> {
    store: &'a ClassProjections,
    /// The tree the request reads: `finish` enters the receipts it stores in the answer reader index against it.
    tree: &'a dm_tree::SemanticTree,
    /// Owners by type index (`TypeId::index`); a type with no retained owner is `None`.
    owners: Vec<Option<Owner<'a>>>,
}
fn source_bearing(value: &SemanticValue) -> bool {
    match value {
        SemanticValue::ModifiedInstance(_) => true,
        SemanticValue::List(entries) => entries
            .iter()
            .any(|(key, value)| key.as_ref().is_some_and(source_bearing) || source_bearing(value)),
        _ => false,
    }
}
pub(super) struct MethodRequest<'a> {
    store: &'a ClassProjections,
    previous: Option<Arc<super::method_roster::MethodRoster>>,
    replacement: Option<Vec<super::method_roster::MethodInput>>,
    next: usize,
}
impl MethodRequest<'_> {
    pub(super) fn push(&mut self, input: super::method_roster::MethodInput) {
        if self.replacement.is_none()
            && self.previous.as_ref().and_then(|old| old.input(self.next)) != Some(&input)
        {
            self.replacement = Some(
                self.previous
                    .as_ref()
                    .map(|old| old.input_prefix(self.next))
                    .unwrap_or_default(),
            );
        }
        if let Some(inputs) = self.replacement.as_mut() {
            inputs.push(input);
        }
        self.next += 1;
    }
    pub(super) fn finish(self) -> Arc<super::method_roster::MethodRoster> {
        // A changed roster is made from the previous one by delta (`MethodRoster::after`).
        let roster = match (self.previous, self.replacement) {
            (Some(previous), None) if previous.len() == self.next => previous,
            (Some(previous), None) => super::method_roster::MethodRoster::shared_after(
                &previous,
                previous.input_prefix(self.next),
            ),
            (Some(previous), Some(inputs)) => {
                super::method_roster::MethodRoster::shared_after(&previous, inputs)
            }
            (None, Some(inputs)) => super::method_roster::MethodRoster::shared(inputs),
            (None, None) => super::method_roster::MethodRoster::shared(Vec::new()),
        };
        self.store.attempt.with_pending(|leases| {
            *leases.methods.lock().unwrap_or_else(|e| e.into_inner()) = Some(roster.clone());
        });
        roster
    }
}
impl ClassProjections {
    /// Borrow the retained owner as a request-scoped pending group. Analysis
    /// can admit values but cannot supersede or publish a build's successful group.
    pub fn with_request(&self, publishable: bool) -> Self {
        let leases = ProjectionLeases {
            values: self.values.lease(),
            types: self.types.lease(),
            methods: Default::default(),
        };
        let attempt = Arc::new(if publishable {
            self.publication.begin(leases)
        } else {
            self.publication.begin_ephemeral(leases)
        });
        Self {
            types: self.types.for_attempt(Arc::clone(&attempt)),
            values: Arc::clone(&self.values),
            publication: Arc::clone(&self.publication),
            attempt,
            hits: AtomicU64::new(0),
            recomputed: AtomicU64::new(0),
            declined: AtomicU64::new(0),
            answers: self.answers.clone(),
        }
    }
    /// Prove owner receipts by `db`'s answer table instead of domain versions (a session with a query database).
    pub(crate) fn with_answers(mut self, db: Option<Arc<crate::query_db::QueryDb>>) -> Self {
        self.answers = db;
        self
    }
    pub fn publish_successful(&self) -> bool {
        self.attempt.publish_successful()
    }
    fn method_candidate(&self) -> Option<Arc<super::method_roster::MethodRoster>> {
        self.attempt
            .with_pending(|leases| {
                leases
                    .methods
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone()
            })
            .flatten()
            .or_else(|| {
                self.publication
                    .with_published(|leases| {
                        leases
                            .methods
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .clone()
                    })
                    .flatten()
            })
    }
    pub(super) fn begin_methods(&self) -> MethodRequest<'_> {
        MethodRequest {
            store: self,
            replacement: None,
            next: 0,
            previous: self.method_candidate(),
        }
    }
    pub(crate) fn census_methods(&self, census: &mut crate::heap_census::HeapCensus) {
        let mut inspect = |leases: &ProjectionLeases| {
            if let Some(roster) = leases
                .methods
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .as_ref()
            {
                if census.arc_object("retained.class_projection.method_roster", roster) {
                    roster.census(census);
                }
            }
        };
        self.attempt.with_pending(&mut inspect);
        self.publication.with_published(&mut inspect);
    }

    /// `defaults`: each occurrence's classified default, indexed by occurrence id (ids are dense in source order).
    pub(super) fn begin<'a>(
        &'a self,
        source: &'a TreeSnapshot,
        order: &[OccurrenceId],
        defaults: &[Option<&'a DefaultValue>],
    ) -> Option<Request<'a>> {
        let tree = source.tree.as_ref();
        #[allow(clippy::type_complexity)]
        type Slot<'a> = Option<(
            SymbolId,
            Vec<u8>,
            Vec<CurrentMemberInput<'a>>,
            Vec<(dm_tree::MemberId, Option<&'a DefaultValue>)>,
        )>;
        let keys = (|| {
            // Owners by type index: one array slot per type, no hashing per member (incremental_core.md section 23,
            // piece 7d). `None` outside: the type has no member; `Some(None)`: its retention is declined.
            let mut slots: Vec<Option<Slot<'a>>> = (0..tree.types().len()).map(|_| None).collect();
            // This scan issues no diagnostics or semantic queries: uncertain input
            // declines retention, leaving original encounter/error order to produce.
            for &id in order {
                let occurrence = source.occurrences.get(id)?;
                let Target::Member(member_id) = occurrence.target else {
                    continue;
                };
                let member = tree.member(member_id)?;
                let slot = slots.get_mut(member.owner.index())?;
                if slot.is_none() {
                    let owner = tree.type_node(member.owner)?.path;
                    let mut key = b"dmbc-owner-projection-v2-exact-input-roster\0".to_vec();
                    key.extend_from_slice(&owner.bits().to_le_bytes());
                    *slot = Some(Some((owner, key, Vec::new(), Vec::new())));
                }
                let slot = slot.as_mut().expect("filled above");
                let default = defaults.get(id.0 as usize).copied().flatten();
                // A source-bearing default disqualifies only its own type. All
                // occurrences still pass current membership/default admission.
                let default = if member.kind == MemberKind::Var {
                    Some(default?)
                } else {
                    None
                };
                if matches!(default, Some(DefaultValue::Scalar(value)) if source_bearing(value)) {
                    *slot = None;
                }
                let Some((_, _, inputs, pending)) = slot.as_mut() else {
                    continue;
                };
                inputs.push(CurrentMemberInput { member, default });
                pending.push((member_id, default));
            }
            Some(slots)
        })();
        let Some(keys) = keys else {
            self.declined.fetch_add(1, Ordering::Relaxed);
            return None;
        };
        let declined = keys
            .iter()
            .filter(|slot| matches!(slot, Some(None)))
            .count();
        self.declined.fetch_add(declined as u64, Ordering::Relaxed);
        let keys: Vec<(usize, _)> = keys
            .into_iter()
            .enumerate()
            .filter_map(|(index, slot)| Some((index, slot??)))
            .collect();
        // Owners are independent: compare each with its retained projection in parallel (43k owners).
        use rayon::prelude::*;
        let owners: Vec<(usize, Owner<'a>)> = self.with_admission(tree, |admission| {
            keys.into_par_iter()
                .map(|(index, (owner, key, inputs, pending))| {
                    let mut rejected_local_input = false;
                    let hit =
                        self.attempt
                            .with_pending(|leases| {
                                leases
                                    .values
                                    .visit_receipted_with(
                                        &key,
                                        &mut |reads| {
                                            admission.first_changed_receipted(reads, |_| {})
                                        },
                                        &mut |value| {
                                        let matches = value.inputs.len() == inputs.len()
                                            && value.values.len() == value.inputs.len()
                                            && inputs.iter().zip(&value.inputs).all(
                                                |(current, previous)| current.matches(previous),
                                            );
                                        rejected_local_input |= !matches;
                                        matches
                                    },
                                    )
                                    .0
                                    .map(|accepted| accepted.value)
                            })
                            .flatten();
                    if hit.is_some() {
                        self.hits.fetch_add(1, Ordering::Relaxed);
                    }
                    let inputs = if hit.is_some() {
                        Vec::new()
                    } else {
                        inputs
                            .into_iter()
                            .map(CurrentMemberInput::into_owned)
                            .collect()
                    };
                    let pending = if hit.is_some() { Vec::new() } else { pending };
                    (
                        index,
                        Owner {
                            path: owner,
                            key,
                            hit,
                            inputs,
                            produced: Vec::new(),
                            rejected_local_input,
                            recorder: RecordingResolver::new(tree),
                            next: 0,
                            pending,
                            prefetched: Default::default(),
                        },
                    )
                })
                .collect()
        });
        let mut slots: Vec<Option<Owner<'a>>> = (0..tree.types().len()).map(|_| None).collect();
        for (index, owner) in owners {
            slots[index] = Some(owner);
        }
        Some(Request {
            store: self,
            tree,
            owners: slots,
        })
    }
    /// Run `f` with this request's receipt admission. With a query database, a stored owner's reads are proven by the
    /// session's answer table (one answer per query, shared with every stage of the request; `DMB_QUERY_VERIFY=1` checks
    /// the tree gives the same answers) and its receipts carry no domain versions. Without one, the tree's domain
    /// versions certify them as before.
    fn with_admission<R>(
        &self,
        tree: &dm_tree::SemanticTree,
        f: impl FnOnce(
            &dm_session::ReceiptAdmission<'_, ResolveQuery, dm_ir::ResolvedMeaning, dm_ir::ReadDomain, dm_tree::SemanticTree>,
        ) -> R,
    ) -> R {
        let answer = |query: &ResolveQuery| Resolver::resolve(tree, *query);
        let answers = self
            .answers
            .as_deref()
            .filter(|db| db.answers_bound_to(tree))
            .map(|db| db.request_answers(&answer));
        let admission = dm_session::ReceiptAdmission::with_oracle(
            tree,
            answers.as_ref().map(|answers| {
                answers as &dyn dm_session::AnswerOracle<dm_ir::ResolveQuery, dm_ir::ResolvedMeaning>
            }),
        );
        f(&admission)
    }
    pub(crate) fn visit_storage(
        &self,
        visitor: impl FnMut(dm_session::ArtifactStorageView<'_, OwnerProjection>),
    ) {
        self.values.visit_storage(visitor);
    }
}
impl Request<'_> {
    pub(super) fn produce(
        &mut self,
        tree: &dm_tree::SemanticTree,
        member_id: dm_tree::MemberId,
        default: Option<&DefaultValue>,
        evaluator: &dyn CapturedFieldEvaluator,
    ) -> Result<MemberContribution, ProjectionError> {
        let member = tree
            .member(member_id)
            .ok_or(ProjectionError::MissingMember)?;
        let Some(owner) = self
            .owners
            .get_mut(member.owner.index())
            .and_then(Option::as_mut)
        else {
            tree.type_node(member.owner)
                .ok_or(ProjectionError::MissingMember)?;
            return member_contribution::produce(tree, member_id, default, true, evaluator);
        };
        let path = owner.path;
        let index = owner.next;
        owner.next += 1;
        if let Some(prefetched) = owner.prefetched.pop_front() {
            let contribution = prefetched?;
            owner.produced.push(contribution.clone());
            return Ok(contribution);
        }
        if let Some(hit) = &owner.hit {
            if let Some(contribution) = hit.values.get(index) {
                return Ok(contribution.clone());
            }
            owner.hit = None;
            // No partial payload is admitted: an unexpected length falls back
            // for this member and declines remembering the incomplete owner.
        }
        owner.recorder.resolve(ResolveQuery::Ancestry(path));
        match member.kind {
            MemberKind::Var => {
                owner.recorder.resolve(ResolveQuery::VarStorage {
                    owner: path,
                    name: member.name,
                });
            }
            MemberKind::Proc | MemberKind::Verb => {
                owner.recorder.resolve(ResolveQuery::OverrideChain {
                    owner: path,
                    name: member.name,
                    verb: member.kind == MemberKind::Verb,
                });
            }
        }
        let contribution = member_contribution::produce(tree, member_id, default, true, evaluator)?;
        owner.produced.push(contribution.clone());
        Ok(contribution)
    }
    /// Compute every missed owner's contributions in parallel, each owner's members in source order with
    /// the same reads `produce` records, so the source-ordered pass only places them. A fresh session or
    /// a cold compile misses every owner (300k members); a hot one misses only changed owners.
    pub(super) fn prefetch(
        &mut self,
        tree: &dm_tree::SemanticTree,
        evaluator: &(dyn CapturedFieldEvaluator + Sync),
    ) {
        use rayon::prelude::*;
        self.owners.par_iter_mut().flatten().for_each(|owner| {
            if owner.hit.is_some() || owner.next != 0 {
                return;
            }
            let path = owner.path;
            for (member_id, default) in std::mem::take(&mut owner.pending) {
                let Some(member) = tree.member(member_id) else {
                    owner.prefetched.push_back(Err(ProjectionError::MissingMember));
                    break;
                };
                owner.recorder.resolve(ResolveQuery::Ancestry(path));
                match member.kind {
                    MemberKind::Var => {
                        owner.recorder.resolve(ResolveQuery::VarStorage {
                            owner: path,
                            name: member.name,
                        });
                    }
                    MemberKind::Proc | MemberKind::Verb => {
                        owner.recorder.resolve(ResolveQuery::OverrideChain {
                            owner: path,
                            name: member.name,
                            verb: member.kind == MemberKind::Verb,
                        });
                    }
                }
                let contribution =
                    member_contribution::produce(tree, member_id, default, true, evaluator);
                let failed = contribution.is_err();
                owner.prefetched.push_back(contribution);
                if failed {
                    break;
                }
            }
        });
    }
    pub(super) fn finish(self) {
        let (store, tree) = (self.store, self.tree);
        store.with_admission(tree, |admission| {
            use rayon::prelude::*;
            // Preparing read receipts and measuring ownership are independent.
            // Keep lease insertion in source order, including under eviction.
            let mut owners = self.owners.into_iter().flatten().filter(|owner| owner.hit.is_none());
            loop {
                let window: Vec<_> = owners.by_ref().take(2048).collect();
                if window.is_empty() {
                    break;
                }
                let prepared: Vec<_> = window.into_par_iter().map(|owner| {
                    if owner.produced.len() != owner.next || owner.next != owner.inputs.len() {
                        return None;
                    }
                    let reads = owner.recorder.reads();
                    let weight = crate::heap_census::resident_owner_projection_weight(
                        &owner.produced,
                        &owner.inputs,
                        &owner.key,
                        &reads,
                    )?;
                    let receipt: dm_session::Receipt<_, _, _> = reads.into();
                    Some((owner, receipt, weight))
                }).collect();
                let mut published = Vec::with_capacity(prepared.len());
                for entry in prepared {
                    let Some((owner, receipt, weight)) = entry else {
                        store.declined.fetch_add(1, Ordering::Relaxed);
                        continue;
                    };
                    store.recomputed.fetch_add(1, Ordering::Relaxed);
                    let noted = receipt.clone();
                    let stored = store.attempt.with_pending(|leases| {
                        if owner.rejected_local_input {
                            // Locator and semantic reads do not contain local defaults
                            // or metadata. Preserve the actual fresh owner after this
                            // rejection; equal ledgers cannot re-admit its old payload.
                            return leases.values.insert_fresh_with_qualified_receipt(
                                owner.key.into(),
                                receipt,
                                weight,
                                || OwnerProjection {
                                    inputs: owner.inputs,
                                    values: owner.produced,
                                },
                            )
                            .is_some();
                        }
                        leases
                            .values
                            .insert_with_receipt(owner.key.into(), receipt, weight, || {
                                OwnerProjection {
                                    inputs: owner.inputs,
                                    values: owner.produced,
                                }
                            })
                            .is_some()
                    });
                    if stored == Some(true) {
                        published.push(noted);
                    }
                }
                // Register only committed receipts against this request's immutable answers.
                published.par_iter().for_each(|receipt| admission.note_recorded(receipt));
            }
        });
    }
}
#[cfg(test)]
#[path = "retained_tests.rs"]
mod tests;
